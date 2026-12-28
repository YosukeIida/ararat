import AppKit
import AraratKit

/// U27h: the Little Window's bar and its two menus. Values from the D-LittleWindow board
/// (colours, radii, the 28 pt buttons, the 8 pt dot) with the design's structural step rule:
/// the bar is 48 pt tall and the ⌘L command bar is
/// 504 pt wide (the board's 500).
@MainActor
public enum LittleWindowMetrics {
    public static let barHeight: CGFloat = 48
    public static let defaultSize = NSSize(width: 640, height: 400)
    public static let minimumSize = NSSize(width: 480, height: 320)
    public static let commandBarWidth: CGFloat = 504
    /// The traffic lights occupy the leading corner; the board starts the profile chip at 84
    /// after them, which the step rule rounds to 80.
    public static let profileInset: CGFloat = 80
    public static let addressInset: CGFloat = 146 // D-LittleWindow's address flex padding.
    public static let trailingInset: CGFloat = 8
    public static let buttonSize: CGFloat = 28
    public static let buttonRadius: CGFloat = 8
    public static let openRadius: CGFloat = 7
    static let minimumOpenWidth: CGFloat = 104
    public static let barBackground = NSColor(srgbRed: 0x23 / 255, green: 0x23 / 255, blue: 0x27 / 255, alpha: 1)
    public static let barText = NSColor(srgbRed: 0xEB / 255, green: 0xEB / 255, blue: 0xEB / 255, alpha: 1)
    public static let barSecondaryText = NSColor(srgbRed: 0xEB / 255, green: 0xEB / 255, blue: 0xEB / 255, alpha: 0.7)
    public static let buttonFill = NSColor(white: 1, alpha: 0.12)
    public static let buttonHoverFill = NSColor(white: 1, alpha: 0.2)
    public static let buttonPressedFill = NSColor(white: 1, alpha: 0.3)
    public static let disabledFill = NSColor(white: 1, alpha: 0.07)
    public static let disabledText = NSColor(srgbRed: 235 / 255, green: 235 / 255, blue: 235 / 255, alpha: 0.4)
    public static let hairline = NSColor(white: 1, alpha: 0.08)
    public static let contentRadius: CGFloat = 10
    public static let toastHeight: CGFloat = 36
    public static let toastRadius: CGFloat = 11
    public static let toastBackground = NSColor(srgbRed: 0x2B / 255, green: 0x2B / 255, blue: 0x30 / 255, alpha: 1)
    public static let menuWidth: CGFloat = 210
    public static let profileMenuWidth: CGFloat = 200
    public static let menuRowHeight: CGFloat = 24
    public static let menuRowRadius: CGFloat = 5
    public static let menuInset: CGFloat = 5
    public static let menuSearchHeight: CGFloat = 26
    public static let menuBackground = NSColor(srgbRed: 0.172, green: 0.172, blue: 0.188, alpha: 1)
}

/// One destination in the Little Window's Open-in menus.
public struct LittleWindowDestination: Equatable, Identifiable {
    public let id: String
    public let title: String
    public init(id: String, title: String) {
        self.id = id
        self.title = title
    }
}

/// The bar's state as one value: what the profile chip, the address, the buttons and the two
/// menus show. The controller builds it from the origin window's snapshot and the page's live
/// tab; the tests read it without a window.
public struct LittleWindowBarModel: Equatable {
    /// The profile the page opened in, by directory name ("Default" for the default profile).
    public var profileName: String = ""
    /// Every profile the workspace has, in snapshot order, for the chip's menu.
    public var profiles: [String] = []
    /// The profile's spaces, in sidebar order.
    public var spaces: [LittleWindowDestination] = []
    /// The most recent space of the profile: the default destination until U27i adds the setting.
    public var defaultSpaceID: String?
    /// The live tab's URL; nil when the Little Window has no page.
    public var pageURL: String?
    public var registrableDomain: String?
    public private(set) var canGoBack = false
    public private(set) var canGoForward = false

    public mutating func updateHistory(active: String?, tabs: [[String: Any]]) {
        let tab = active.flatMap { id in tabs.first { $0["live_id"] as? String == id } }
        canGoBack = tab?["canGoBack"] as? Bool ?? false
        canGoForward = tab?["canGoForward"] as? Bool ?? false
    }

    var addressSymbol: String {
        if address.showsGear { return "gearshape" }
        return pageURL.flatMap { URL(string: $0)?.scheme?.lowercased() } == "https" ? "lock" : "globe"
    }
    public var passwordOfferTitle: String?
    /// What is typed into the space menu's search field.
    public var search: String = ""

    public init() {}

    /// The destination ⌘O opens in: the stored default, else the profile's first space.
    public var destination: LittleWindowDestination? {
        spaces.first { $0.id == defaultSpaceID } ?? spaces.first
    }

    /// U27i D9: a stored default that names a space of this profile, or nil so the caller asks
    /// the core for the profile's most recent space (the built-in value and the fallback for a
    /// named space of another profile or a deleted one).
    public static func namedDestination(_ openIn: LittleWindowOpenIn, spaces: [LittleWindowDestination]) -> String? {
        guard case .space(let id) = openIn, spaces.contains(where: { $0.id == id }) else { return nil }
        return id
    }

    public var openInTitle: String {
        destination.map { "Open in \($0.title)" } ?? "Open in"
    }

    /// No page, no space or no destination leaves Open disabled (the bar still shows it). A
    /// page that is the placeholder (about:blank, the new-tab page) has nothing to open yet.
    public var openEnabled: Bool {
        guard destination != nil else { return false }
        return !address.showsPlaceholder && !address.text.isEmpty
    }

    /// The space menu's rows after its search field: every space of the profile, no Most Recent.
    public var filteredSpaces: [LittleWindowDestination] {
        let query = search.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return spaces }
        return spaces.filter { $0.title.localizedCaseInsensitiveContains(query) }
    }

    /// The address follows URLFieldContent's rule, the same one the sidebar's field uses.
    public var address: URLFieldContent {
        URLFieldContent(url: pageURL, hasTab: pageURL != nil)
    }

    public var addressText: String {
        address.showsPlaceholder ? URLFieldContent.placeholderText : address.text
    }

    public var copyEnabled: Bool { address.canCopy }
}

@MainActor
class LittleWindowFocusButton: SpacePressButton {
    override var acceptsFirstResponder: Bool {
        guard URLFieldButton.fullKeyboardAccess() else { return super.acceptsFirstResponder }
        return isEnabled && !refusesFirstResponder && NSApp.currentEvent?.type != .leftMouseDown
    }

    override var focusRingMaskBounds: NSRect { bounds }
    override func drawFocusRingMask() {
        let radius = LittleWindowMetrics.buttonRadius
        NSBezierPath(roundedRect: bounds, xRadius: radius, yRadius: radius).fill()
    }
}

/// The profile chip: the board's 8 pt dot, the profile's name and a chevron, in one 28 pt
/// button with the bar's dark fills.
@MainActor
final class LittleWindowProfileChip: LittleWindowFocusButton {
    private let dot = NSView()
    private let name = NSTextField(labelWithString: "Default")
    private let chevron = NSImageView()
    private var hovering = false
    private var pressed = false
    private var tracking: NSTrackingArea?

    init() {
        super.init(frame: .zero)
        title = ""
        isBordered = false
        bezelStyle = .inline
        wantsLayer = true
        layer?.cornerRadius = LittleWindowMetrics.buttonRadius
        target = self
        action = #selector(clicked(_:))
        dot.wantsLayer = true
        dot.layer?.backgroundColor = NSColor(srgbRed: 0x5A / 255, green: 0xA7 / 255, blue: 0xE8 / 255, alpha: 1).cgColor
        dot.layer?.cornerRadius = 4
        addSubview(dot)
        name.font = .systemFont(ofSize: 12, weight: .medium)
        name.textColor = LittleWindowMetrics.barText
        addSubview(name)
        chevron.image = NSImage(systemSymbolName: "chevron.down", accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 9, weight: .semibold))
        chevron.contentTintColor = LittleWindowMetrics.barSecondaryText
        addSubview(chevron)
        updateFill()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    var fullWidth: CGFloat { 35 + ceil(name.intrinsicContentSize.width) + chevron.intrinsicContentSize.width }

    func setName(_ value: String) {
        name.stringValue = value
        toolTip = value
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let compact = bounds.width < fullWidth
        name.isHidden = compact
        chevron.isHidden = compact
        dot.frame = NSRect(x: compact ? bounds.midX - 4 : 9, y: bounds.midY - 4, width: 8, height: 8)
        guard !compact else { return }
        name.sizeToFit()
        name.setFrameOrigin(NSPoint(x: 23, y: floor(bounds.midY - name.frame.height / 2)))
        chevron.frame = NSRect(x: name.frame.maxX + 4, y: 7, width: chevron.intrinsicContentSize.width, height: 14)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self, userInfo: nil)
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        hovering = true
        updateFill()
    }

    override func mouseExited(with event: NSEvent) {
        hovering = false
        updateFill()
    }

    override func mouseDown(with event: NSEvent) {
        pressed = true
        updateFill()
        super.mouseDown(with: event)
        pressed = false
        updateFill()
    }

    @objc private func clicked(_ sender: Any?) {}

    private func updateFill() {
        layer?.backgroundColor = (pressed ? LittleWindowMetrics.buttonPressedFill
            : hovering ? LittleWindowMetrics.buttonHoverFill
            : LittleWindowMetrics.buttonFill).cgColor
    }
}

/// A bar button with the board's dark fills and hover/pressed states. Text buttons draw a
/// label (and a trailing keycap); icon buttons draw an SF Symbol.
@MainActor
class LittleWindowActionButton: LittleWindowFocusButton {
    override func accessibilityPerformPress() -> Bool {
        guard isEnabled else { return false }
        performClick(nil)
        return true
    }
}

@MainActor
final class LittleWindowBarButton: LittleWindowActionButton {
    enum Style { case icon, text, chevron }

    let style: Style
    private var hovering = false
    private(set) var pressed = false
    private var tracking: NSTrackingArea?
    private let label = NSTextField(labelWithString: "")
    private let caps = NSTextField(labelWithString: "⌘O")

    init(style: Style, symbol: String?, title: String = "", caps: String? = nil) {
        self.style = style
        super.init(frame: .zero)
        self.title = ""
        isBordered = false
        bezelStyle = .inline
        wantsLayer = true
        layer?.cornerRadius = style == .text ? LittleWindowMetrics.openRadius : LittleWindowMetrics.buttonRadius
        target = self
        action = #selector(clicked(_:))
        if let symbol {
            image = NSImage(systemSymbolName: symbol, accessibilityDescription: title.isEmpty ? nil : title)?
                .withSymbolConfiguration(.init(pointSize: 13, weight: .regular))
            imagePosition = .imageOnly
        }
        if style == .text {
            label.lineBreakMode = .byTruncatingTail
            label.stringValue = title
            label.font = .systemFont(ofSize: 12, weight: .medium)
            addSubview(label)
            self.caps.stringValue = caps ?? ""
            self.caps.font = .systemFont(ofSize: 12)
            addSubview(self.caps)
        }
        updateFill()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self, userInfo: nil)
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        hovering = true
        updateFill()
    }

    override func mouseExited(with event: NSEvent) {
        hovering = false
        updateFill()
    }

    override func mouseDown(with event: NSEvent) {
        pressed = true
        updateFill()
        super.mouseDown(with: event)
        pressed = false
        updateFill()
    }

    override func viewDidHide() {
        super.viewDidHide()
        hovering = false
        pressed = false
        updateFill()
    }

    @objc private func clicked(_ sender: Any?) {}

    var checkPressed: Bool { pressed }

    func fitTitle(in available: CGFloat) -> CGFloat {
        let titleWidth = 20 + ceil(label.intrinsicContentSize.width)
        let fullWidth = titleWidth + 5 + ceil(caps.intrinsicContentSize.width)
        caps.isHidden = available < fullWidth
        return caps.isHidden ? min(titleWidth, available) : fullWidth
    }

    func setTitle(_ title: String) {
        label.stringValue = title
        needsLayout = true
    }

    override func layout() {
        super.layout()
        guard style == .text else { return }
        label.sizeToFit()
        let pad: CGFloat = bounds.width < LittleWindowMetrics.minimumOpenWidth ? 3 : 10
        label.frame.size.width = min(label.frame.width, max(0, bounds.width - 2 * pad))
        caps.sizeToFit()
        label.setFrameOrigin(NSPoint(x: pad, y: floor(bounds.midY - label.frame.height / 2)))
        caps.setFrameOrigin(NSPoint(x: label.frame.maxX + 5, y: floor(bounds.midY - caps.frame.height / 2)))
    }

    func updateFill() {
        guard let layer else { return }
        if !isEnabled {
            layer.backgroundColor = (style == .icon ? NSColor.clear : LittleWindowMetrics.disabledFill).cgColor
            label.textColor = LittleWindowMetrics.disabledText
            caps.textColor = LittleWindowMetrics.disabledText
            return
        }
        layer.backgroundColor = (pressed ? LittleWindowMetrics.buttonPressedFill
            : hovering ? LittleWindowMetrics.buttonHoverFill
            : style == .icon ? NSColor.clear : LittleWindowMetrics.buttonFill).cgColor
        label.textColor = LittleWindowMetrics.barText
        caps.textColor = LittleWindowMetrics.barSecondaryText
    }

    override var isEnabled: Bool {
        didSet { updateFill() }
    }
}

@MainActor
final class LittleWindowAddressButton: LittleWindowActionButton {
    private var drag: WindowDrag.Held?
    private var press: NSPoint?
    private var hover: NSTrackingArea?

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let hover { removeTrackingArea(hover) }
        let area = NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
                                  owner: self, userInfo: nil)
        addTrackingArea(area)
        hover = area
    }

    override func mouseEntered(with event: NSEvent) { layer?.backgroundColor = LittleWindowMetrics.buttonHoverFill.cgColor }
    override func mouseExited(with event: NSEvent) { layer?.backgroundColor = nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    override func mouseDown(with event: NSEvent) {
        press = WindowDrag.screenPoint(of: event, in: self)
        drag = WindowDrag.Held(in: self, with: event)
    }

    override func mouseDragged(with event: NSEvent) {
        let point = WindowDrag.screenPoint(of: event, in: self)
        if !withinClick(point) { press = nil }
        drag?.dragged(to: point)
    }

    private func withinClick(_ point: NSPoint) -> Bool {
        guard let press else { return false }
        return hypot(point.x - press.x, point.y - press.y) <= WindowDrag.dragThreshold
    }

    override func mouseUp(with event: NSEvent) {
        let clicked = withinClick(WindowDrag.screenPoint(of: event, in: self))
        press = nil
        drag = nil
        if clicked { performClick(nil) }
    }
}

@MainActor
public class PopupBarView: NSView {
    public var checkAddressText: String { address.stringValue }
    fileprivate let glyph = NSImageView()
    fileprivate let address = NSTextField(labelWithString: "")
    private var windowDrag: WindowDrag.Held?

    public override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.backgroundColor = LittleWindowMetrics.barBackground.cgColor
        translatesAutoresizingMaskIntoConstraints = false

        let hairline = NSView()
        hairline.wantsLayer = true
        hairline.layer?.backgroundColor = LittleWindowMetrics.hairline.cgColor
        hairline.translatesAutoresizingMaskIntoConstraints = false
        addSubview(hairline)

        address.font = .systemFont(ofSize: 13)
        address.textColor = LittleWindowMetrics.barText
        address.alignment = .left
        address.lineBreakMode = .byTruncatingTail
        address.translatesAutoresizingMaskIntoConstraints = false
        address.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        glyph.contentTintColor = LittleWindowMetrics.barSecondaryText
        glyph.translatesAutoresizingMaskIntoConstraints = false
        addSubview(glyph)
        addSubview(address)

        NSLayoutConstraint.activate([
            hairline.leadingAnchor.constraint(equalTo: leadingAnchor),
            hairline.trailingAnchor.constraint(equalTo: trailingAnchor),
            hairline.bottomAnchor.constraint(equalTo: bottomAnchor),
            hairline.heightAnchor.constraint(equalToConstant: 1),
        ])
    }

    private var buttonConstraints: [NSLayoutConstraint] = []

    public override func viewWillMove(toWindow newWindow: NSWindow?) {
        releaseButtons()
        let center = NotificationCenter.default
        center.removeObserver(self, name: NSWindow.willEnterFullScreenNotification, object: window)
        center.removeObserver(self, name: NSWindow.didExitFullScreenNotification, object: window)
        super.viewWillMove(toWindow: newWindow)
    }

    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard let window else { return }
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(releaseButtons), name: NSWindow.willEnterFullScreenNotification, object: window)
        center.addObserver(self, selector: #selector(pinButtons), name: NSWindow.didExitFullScreenNotification, object: window)
        if !window.styleMask.contains(.fullScreen) { pinButtons() }
    }

    @objc private func releaseButtons() {
        guard !buttonConstraints.isEmpty else { return }
        NSLayoutConstraint.deactivate(buttonConstraints)
        for type in WindowChrome.types {
            window?.standardWindowButton(type)?.translatesAutoresizingMaskIntoConstraints = true
        }
        buttonConstraints.removeAll()
    }

    @objc private func pinButtons() {
        guard let window, buttonConstraints.isEmpty else { return }
        let frames = WindowChrome.buttonFrames(windowHeight: LittleWindowMetrics.barHeight,
                                               centerFromTop: LittleWindowMetrics.barHeight / 2)
        for (type, frame) in zip(WindowChrome.types, frames) {
            guard let button = window.standardWindowButton(type), let parent = button.superview else { continue }
            button.translatesAutoresizingMaskIntoConstraints = false
            buttonConstraints += [
                button.centerXAnchor.constraint(equalTo: parent.leftAnchor, constant: frame.midX),
                button.centerYAnchor.constraint(equalTo: parent.topAnchor, constant: frame.midY),
                button.widthAnchor.constraint(equalToConstant: frame.width),
                button.heightAnchor.constraint(equalToConstant: frame.height),
            ]
        }
        NSLayoutConstraint.activate(buttonConstraints)
    }

    public override func hitTest(_ point: NSPoint) -> NSView? {
        if WindowChrome.button(at: point, in: self) != nil { return self }
        let target = super.hitTest(point)
        return target === address || target === glyph ? self : target
    }

    public override func mouseDown(with event: NSEvent) {
        if WindowChrome.pressButton(with: event, in: self) { return }
        windowDrag = WindowDrag.Held(in: self, with: event)
    }

    public override func mouseDragged(with event: NSEvent) {
        windowDrag?.dragged(to: WindowDrag.screenPoint(of: event, in: self))
    }

    public override func mouseUp(with event: NSEvent) {
        windowDrag?.released(at: WindowDrag.screenPoint(of: event, in: self))
        windowDrag = nil
    }

    public override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    // AppKit's title-strip drag must not run beside WindowDrag's stored-press drag.
    public override var mouseDownCanMoveWindow: Bool { false }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }
}

@MainActor
public final class PrivatePopupBarView: PopupBarView {
    public override init(frame: NSRect) {
        super.init(frame: frame)
        glyph.image = PrivateMaskGlyph.image(size: 16)
        glyph.setAccessibilityElement(false)
        address.setAccessibilityLabel("Private Browsing, Address")
        let center = address.centerXAnchor.constraint(equalTo: centerXAnchor, constant: 12)
        center.priority = .init(rawValue: 249)
        NSLayoutConstraint.activate([
            glyph.widthAnchor.constraint(equalToConstant: 16),
            glyph.heightAnchor.constraint(equalToConstant: 16),
            glyph.centerYAnchor.constraint(equalTo: centerYAnchor),
            glyph.leftAnchor.constraint(greaterThanOrEqualTo: leftAnchor, constant: LittleWindowMetrics.profileInset),
            address.leftAnchor.constraint(equalTo: glyph.rightAnchor, constant: 8),
            address.rightAnchor.constraint(lessThanOrEqualTo: rightAnchor, constant: -8),
            address.centerYAnchor.constraint(equalTo: centerYAnchor),
            center,
        ])
    }

    public func update(url: String?) {
        let content = URLFieldContent(url: url, hasTab: url != nil)
        address.stringValue = content.text
        address.lineBreakMode = content.lineBreakMode
    }

    public var checkMaskVisible: Bool {
        glyph.image != nil && !glyph.isHidden && glyph.frame.maxX < address.frame.minX && bounds.contains(glyph.frame)
    }
}

@MainActor
public final class LittleWindowBarView: PopupBarView, KeyboardNavigableBar {
    public var historyEnabled = true {
        didSet { apply() }
    }
    public var onAddress: (() -> Void)?
    public var onHistory: ((Bool) -> Void)?
    let addressButton = LittleWindowAddressButton(frame: .zero)
    let backButton = LittleWindowBarButton(style: .icon, symbol: "chevron.left", title: "Back")
    let forwardButton = LittleWindowBarButton(style: .icon, symbol: "chevron.right", title: "Forward")
    public var onProfile: (() -> Void)?
    public var onCopy: (() -> Void)?
    public var onPasswordOffer: (() -> Void)?
    public var onExtensions: (() -> Void)?
    public var onOpen: (() -> Void)?
    public var onChooseSpace: (() -> Void)?

    public var model = LittleWindowBarModel() {
        didSet { if model != oldValue { apply() } }
    }

    private let profileButton = LittleWindowProfileChip()
    public var profileEnabled: Bool {
        get { profileButton.isEnabled }
        set {
            profileButton.isEnabled = newValue
            profileButton.alphaValue = newValue ? 1 : 0.5
        }
    }
    private let copyButton = LittleWindowBarButton(style: .icon, symbol: "link", title: "Copy Link")
    private let passwordOfferButton = LittleWindowBarButton(style: .icon, symbol: "key")
    private let extensionsButton = LittleWindowBarButton(style: .icon, symbol: "square.grid.2x2", title: "Extensions")
    private let openButton = LittleWindowBarButton(style: .text, symbol: nil, title: "Open in", caps: "⌘O")
    private let chevronButton = LittleWindowBarButton(style: .chevron, symbol: "chevron.down", title: "Choose a space")

    public override init(frame: NSRect) {
        super.init(frame: frame)
        appearance = NSAppearance(named: .darkAqua)
        // The profile chip: the board's 8 pt dot, the profile's name and a chevron.
        profileButton.target = self
        profileButton.action = #selector(profileClicked(_:))
        profileButton.setAccessibilityLabel("Profile")
        addSubview(profileButton)
        for (button, name) in [(backButton, "Back"), (forwardButton, "Forward")] {
            button.target = self
            button.action = #selector(historyClicked(_:))
            button.setAccessibilityElement(true)
            button.setAccessibilityRole(.button)
            button.setAccessibilityLabel(name)
            button.toolTip = name
            addSubview(button)
        }
        addressButton.identifier = NSUserInterfaceItemIdentifier("little-address")
        addressButton.title = ""
        addressButton.isBordered = false
        addressButton.wantsLayer = true
        addressButton.layer?.cornerRadius = LittleWindowMetrics.buttonRadius
        address.translatesAutoresizingMaskIntoConstraints = true
        glyph.translatesAutoresizingMaskIntoConstraints = true
        addressButton.target = self
        addressButton.action = #selector(addressClicked(_:))
        addressButton.setAccessibilityElement(true)
        addressButton.setAccessibilityRole(.button)
        address.cell?.setAccessibilityElement(false)
        glyph.cell?.setAccessibilityElement(false)
        addSubview(addressButton)

        copyButton.target = self
        copyButton.action = #selector(copyClicked(_:))
        copyButton.setAccessibilityLabel("Copy Link")
        copyButton.toolTip = "Copy Link"
        addSubview(copyButton)
        passwordOfferButton.target = self
        passwordOfferButton.action = #selector(passwordOfferClicked(_:))
        addSubview(passwordOfferButton)
        extensionsButton.target = self
        extensionsButton.action = #selector(extensionsClicked(_:))
        extensionsButton.setAccessibilityLabel("Extensions")
        extensionsButton.toolTip = "Extensions"
        addSubview(extensionsButton)
        openButton.target = self
        openButton.action = #selector(openClicked(_:))
        openButton.identifier = NSUserInterfaceItemIdentifier("little-open")
        addSubview(openButton)
        chevronButton.target = self
        chevronButton.action = #selector(spaceClicked(_:))
        chevronButton.identifier = NSUserInterfaceItemIdentifier("little-space-menu")
        addSubview(chevronButton)

        apply()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    private var minimumAddressWidth: CGFloat = 72

    private var offerWidth: CGFloat { passwordOfferButton.isHidden ? 0 : 28 }

    private func updateAddressLayout() {
        let room = bounds.width - LittleWindowMetrics.profileInset - offerWidth - 8
        let content = model.address
        let wrap = room > 0 && minimumAddressWidth > room && content.isHost
        address.cell?.usesSingleLineMode = !wrap
        address.maximumNumberOfLines = wrap ? 0 : 1
        address.lineBreakMode = wrap ? .byCharWrapping : content.lineBreakMode
        address.preferredMaxLayoutWidth = wrap ? room : 0
        invalidateIntrinsicContentSize()
    }

    public override var intrinsicContentSize: NSSize {
        let height = address.preferredMaxLayoutWidth > 0 ? ceil(address.intrinsicContentSize.height) + 32 : 0
        return NSSize(width: NSView.noIntrinsicMetric, height: max(LittleWindowMetrics.barHeight, height))
    }

    public override func setFrameSize(_ newSize: NSSize) {
        let changed = newSize.width != frame.width
        super.setFrameSize(newSize)
        if changed { updateAddressLayout() }
    }

    public override func layout() {
        super.layout()
        let width = bounds.width
        let button = LittleWindowMetrics.buttonSize
        let tools = 2 * button + 12
        let openMinimum = LittleWindowMetrics.minimumOpenWidth
        let fixed = LittleWindowMetrics.profileInset + 2 * button + 4 + 25 + LittleWindowMetrics.trailingInset
        let available = width - fixed - offerWidth - minimumAddressWidth
        let stacked = available < button + openMinimum + 8
        let tight = available < button + openMinimum + 48
        let tiny = stacked && width < 300
        let arrow: CGFloat = tiny ? 18 : button
        let inset: CGFloat = tight ? 4 : 16
        let pad: CGFloat = tight ? 2 : 6
        let budget = available - 2 * inset - (tight ? 0 : 16)
        copyButton.isHidden = budget < button + tools + openMinimum
        extensionsButton.isHidden = copyButton.isHidden
        let toolWidth = copyButton.isHidden ? 0 : tools
        let compact = copyButton.isHidden || budget < profileButton.fullWidth + tools + openMinimum
        let profileWidth = compact ? (tiny ? 16 : button) : profileButton.fullWidth
        let controlsY = stacked ? bounds.minY + 12 : bounds.midY
        let addressY = stacked ? (bounds.maxY + 24) / 2 : bounds.midY

        @MainActor func place(_ view: NSView, _ x: CGFloat, _ w: CGFloat, y: CGFloat, height: CGFloat) {
            view.frame = NSRect(x: x, y: floor(y - height / 2), width: w, height: height)
        }

        let controlHeight: CGFloat = stacked ? 22 : button
        place(backButton, LittleWindowMetrics.profileInset, arrow, y: controlsY, height: controlHeight)
        place(forwardButton, backButton.frame.maxX, arrow, y: controlsY, height: controlHeight)
        place(profileButton, forwardButton.frame.maxX + (tiny ? 0 : 4), profileWidth, y: controlsY, height: controlHeight)
        var right = width - (tiny ? 4 : LittleWindowMetrics.trailingInset)
        @MainActor func trailing(_ view: NSView, _ w: CGFloat, gap: CGFloat) {
            guard !view.isHidden else { view.frame = .zero; return }
            right -= gap + w
            place(view, right, w, y: controlsY, height: controlHeight)
        }
        trailing(chevronButton, tiny ? 18 : 24, gap: 0)
        let openRoom = stacked ? right - profileButton.frame.maxX - 5 : budget - profileWidth - toolWidth
        trailing(openButton, openButton.fitTitle(in: max(0, openRoom)), gap: 1)
        trailing(extensionsButton, button, gap: 8)
        trailing(copyButton, button, gap: 4)
        if stacked { right = width - 4 }
        if !passwordOfferButton.isHidden {
            right -= offerWidth
            place(passwordOfferButton, right, 24, y: addressY, height: 24)
        }

        let left = stacked ? LittleWindowMetrics.profileInset : profileButton.frame.maxX + inset
        let room = max(0, right - inset - left)
        let wrap = address.lineBreakMode == .byCharWrapping
        glyph.isHidden = room < minimumAddressWidth + 16
        let icon: CGFloat = glyph.isHidden ? 0 : 16
        let group = wrap ? room : min(room, icon + ceil(address.intrinsicContentSize.width) + 4)
        let center = (LittleWindowMetrics.addressInset + right) / 2
        let start = max(left, min(floor(center - group / 2), right - inset - group))
        let height = wrap ? max(0, bounds.height - 28) : address.intrinsicContentSize.height
        place(glyph, start, glyph.isHidden ? 0 : 12, y: addressY, height: 12)
        place(address, start + icon, group - icon, y: addressY, height: height)
        place(addressButton, start - pad, group + 2 * pad, y: addressY, height: stacked ? bounds.height - 24 : button)
    }

    package var focusButtons: [NSButton] {
        [backButton, forwardButton, profileButton, addressButton, passwordOfferButton,
         copyButton, extensionsButton, openButton, chevronButton]
    }

    public var checkBarFrame: NSRect { frame }
    public var checkProfileTitle: String { model.profileName }
    public var checkAddressPlaceholder: Bool { model.address.showsPlaceholder }
    public var checkOpenTitle: String { model.openInTitle }
    public var checkOpenEnabled: Bool { openButton.isEnabled }
    public var checkCopyEnabled: Bool { copyButton.isEnabled }
    public var checkExtensionsEnabled: Bool { extensionsButton.isEnabled }
    public var checkButtonFrames: [String: NSRect] {
        ["back": backButton.frame, "forward": forwardButton.frame, "profile": profileButton.frame, "copy": copyButton.frame, "extensions": extensionsButton.frame,
         "open": openButton.frame, "chevron": chevronButton.frame, "address": address.frame, "glyph": glyph.frame]
    }
    public var checkOpenFrame: NSRect { openButton.frame }
    public var checkChevronFrame: NSRect { chevronButton.frame }
    public var checkProfileFrame: NSRect { profileButton.frame }
    public var checkCopyFrame: NSRect { copyButton.frame }
    public var checkPasswordOfferButton: NSButton { passwordOfferButton }
    public var checkExtensionsFrame: NSRect { extensionsButton.frame }

    public func checkClickProfile() { profileButton.performClick(nil) }
    public func checkClickCopy() { copyButton.performClick(nil) }
    public func checkClickExtensions() { extensionsButton.performClick(nil) }
    public func checkClickOpen() { openButton.performClick(nil) }
    public func checkClickChevron() { chevronButton.performClick(nil) }

    private func apply() {
        profileButton.setName(model.profileName)
        let content = model.address
        address.stringValue = model.addressText
        minimumAddressWidth = 72
        if case .host(let host) = content.kind, let font = address.font {
            let suffix: String
            if let domain = model.registrableDomain, host.hasSuffix("." + domain) {
                suffix = "…." + domain
            } else {
                suffix = host
            }
            minimumAddressWidth = max(108, ceil((suffix as NSString).size(withAttributes: [.font: font]).width) + 8)
        }
        address.textColor = model.address.showsPlaceholder ? LittleWindowMetrics.barSecondaryText : LittleWindowMetrics.barText
        glyph.image = NSImage(systemSymbolName: model.addressSymbol,
                              accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: 10, weight: .regular))
        openButton.setTitle(model.openInTitle)
        openButton.toolTip = model.openInTitle
        openButton.setAccessibilityLabel(model.openInTitle)
        openButton.isEnabled = model.openEnabled
        let menu = model.destination.map { "Choose a space. ⌘O opens in \($0.title)" } ?? "Choose a space"
        chevronButton.toolTip = menu
        chevronButton.setAccessibilityLabel(menu)
        copyButton.isEnabled = model.copyEnabled
        passwordOfferButton.showPasswordOffer(model.passwordOfferTitle)
        updateAddressLayout()
        needsLayout = true
        extensionsButton.isEnabled = true
        setAccessibilityLabel("Little Window bar")
        profileButton.setAccessibilityValue(model.profileName)
        let scheme = model.pageURL.flatMap { URL(string: $0)?.scheme?.lowercased() }
        let connection = switch scheme {
        case "http": ", HTTP"
        case "https": ", HTTPS"
        default: ""
        }
        addressButton.setAccessibilityLabel("Address, \(model.addressText)\(connection)")
        addressButton.toolTip = "Edit Address (⌘L)\(connection)"
        backButton.isEnabled = historyEnabled && model.canGoBack
        forwardButton.isEnabled = historyEnabled && model.canGoForward
    }

    @objc private func addressClicked(_ sender: Any?) { onAddress?() }
    @objc private func historyClicked(_ sender: NSButton) { onHistory?(sender === forwardButton) }
    @objc private func profileClicked(_ sender: Any?) { onProfile?() }
    @objc private func copyClicked(_ sender: Any?) { onCopy?() }
    @objc private func passwordOfferClicked(_ sender: Any?) { onPasswordOffer?() }
    @objc private func extensionsClicked(_ sender: Any?) { onExtensions?() }
    @objc private func openClicked(_ sender: Any?) { onOpen?() }
    @objc private func spaceClicked(_ sender: Any?) { onChooseSpace?() }
}

@MainActor
private final class LittleWindowSearchField: NSSearchField {
    override var searchTextBounds: NSRect {
        var rect = super.searchTextBounds
        let trailing = rect.maxX
        rect.origin.x = max(rect.minX, searchButtonBounds.maxX + 4)
        rect.size.width = max(0, trailing - rect.minX)
        return rect
    }
}

/// One row of the profile or space menu: the board's 24 pt item, 5 pt radius, the accent fill
/// on hover, a check mark on the current profile.
@MainActor
public final class LittleWindowMenuPanel: NSView {
    public struct Row: Equatable {
        public let id: String
        public let title: String
        public let selected: Bool
        public init(id: String, title: String, selected: Bool = false) {
            self.id = id
            self.title = title
            self.selected = selected
        }
    }

    public var rows: [Row] = [] { didSet { rebuild() } }
    private let showsSearch: Bool
    public var onSelect: (String) -> Void = { _ in }
    public var onSearch: (String) -> Void = { _ in }
    public private(set) var searchText = ""
    private let stack = NSStackView()
    private let searchField = LittleWindowSearchField()
    private var rowViews: [NSButton] = []
    public override var isFlipped: Bool { true }

    public init(width: CGFloat, rows: [Row], showsSearch: Bool) {
        self.rows = rows
        self.showsSearch = showsSearch
        super.init(frame: NSRect(x: 0, y: 0, width: width, height: 0))
        appearance = NSAppearance(named: .darkAqua)
        wantsLayer = true
        layer?.backgroundColor = LittleWindowMetrics.menuBackground.cgColor
        layer?.cornerRadius = 8

        searchField.translatesAutoresizingMaskIntoConstraints = false
        searchField.placeholderString = "Search spaces"
        searchField.font = .systemFont(ofSize: 12)
        searchField.focusRingType = .none
        searchField.target = self
        searchField.action = #selector(searchChanged(_:))
        searchField.sendsSearchStringImmediately = true
        searchField.setAccessibilityLabel("Search spaces")
        stack.orientation = .vertical
        stack.spacing = 2
        stack.alignment = .width
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        let inset = LittleWindowMetrics.menuInset
        if showsSearch {
            addSubview(searchField)
            NSLayoutConstraint.activate([
                searchField.topAnchor.constraint(equalTo: topAnchor, constant: inset + 1),
                searchField.leadingAnchor.constraint(equalTo: leadingAnchor, constant: inset + 1),
                searchField.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -inset - 1),
                searchField.heightAnchor.constraint(equalToConstant: LittleWindowMetrics.menuSearchHeight),
                stack.topAnchor.constraint(equalTo: searchField.bottomAnchor, constant: 5),
            ])
        } else {
            stack.topAnchor.constraint(equalTo: topAnchor, constant: inset).isActive = true
        }
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: inset),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -inset),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -inset),
        ])
        rebuild()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    public var checkRowTitles: [String] { rows.map(\.title) }
    public var checkWidth: CGFloat { frame.width }
    public var checkHeight: CGFloat { frame.height }
    public var checkSearchField: NSSearchField { searchField }

    public func checkTypeSearch(_ text: String) {
        searchText = text
        searchField.stringValue = text
        onSearch(text)
    }

    public func checkClickRow(_ id: String) {
        guard let index = rows.firstIndex(where: { $0.id == id }), rowViews.indices.contains(index) else { return }
        rowViews[index].performClick(nil)
    }

    private func rebuild() {
        for view in rowViews { stack.removeArrangedSubview(view); view.removeFromSuperview() }
        rowViews.removeAll()
        for row in rows {
            let button = LittleWindowMenuRowButton(row: row, showsSearch: showsSearch)
            button.target = self
            button.action = #selector(rowClicked(_:))
            button.translatesAutoresizingMaskIntoConstraints = false
            stack.addArrangedSubview(button)
            button.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
            rowViews.append(button)
        }
        let height = LittleWindowMetrics.menuInset * 2 + (showsSearch ? LittleWindowMetrics.menuSearchHeight + 6 : 0)
            + CGFloat(rows.count) * LittleWindowMetrics.menuRowHeight + CGFloat(max(0, rows.count - 1)) * stack.spacing
        setFrameSize(NSSize(width: frame.width, height: height))
    }

    @objc private func rowClicked(_ sender: LittleWindowMenuRowButton) { onSelect(sender.row.id) }

    @objc private func searchChanged(_ sender: NSSearchField) {
        searchText = sender.stringValue
        onSearch(sender.stringValue)
    }
}

/// A menu row: the check mark on the current profile, the title, the blue hover fill.
@MainActor
private final class LittleWindowMenuRowButton: NSButton {
    let row: LittleWindowMenuPanel.Row
    private let selectedFill: Bool
    private var tracking: NSTrackingArea?
    private static let blue = NSColor(srgbRed: 0x34 / 255, green: 0x78 / 255, blue: 0xF6 / 255, alpha: 1)
    override var alignmentRectInsets: NSEdgeInsets { NSEdgeInsetsZero }

    init(row: LittleWindowMenuPanel.Row, showsSearch: Bool) {
        self.row = row
        selectedFill = showsSearch && row.selected
        super.init(frame: .zero)
        isBordered = false
        bezelStyle = .inline
        wantsLayer = true
        layer?.cornerRadius = LittleWindowMetrics.menuRowRadius
        translatesAutoresizingMaskIntoConstraints = false
        heightAnchor.constraint(equalToConstant: LittleWindowMetrics.menuRowHeight).isActive = true
        title = ""
        let label = NSTextField(labelWithString: row.title)
        label.font = .systemFont(ofSize: 13)
        label.textColor = LittleWindowMetrics.barText
        label.lineBreakMode = .byTruncatingTail
        label.setAccessibilityHidden(true)
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        let check = NSTextField(labelWithString: row.selected ? "✓" : "")
        check.textColor = LittleWindowMetrics.barText
        check.setAccessibilityHidden(true)
        check.translatesAutoresizingMaskIntoConstraints = false
        addSubview(check)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 28),
            label.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -8),
            label.centerYAnchor.constraint(equalTo: centerYAnchor),
            check.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            check.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        updateFill()
        setAccessibilityLabel(row.title)
        if row.selected { setAccessibilityValue("Selected") }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self, userInfo: nil)
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        updateFill(hovered: true)
    }

    override func mouseExited(with event: NSEvent) {
        updateFill()
    }

    private func updateFill(hovered: Bool = false) {
        layer?.backgroundColor = (hovered || selectedFill ? Self.blue : .clear).cgColor
    }
}

@MainActor
package protocol KeyboardNavigableBar: AnyObject {
    var focusButtons: [NSButton] { get }
}

package extension KeyboardNavigableBar where Self: NSView {
    func handleTab(_ event: NSEvent, focusPage: (Bool) -> Bool) -> Bool {
        guard event.keyCode == 48,
              event.modifierFlags.intersection([.command, .option, .control, .function]).isEmpty,
              let button = window?.firstResponder as? NSButton, button.superview === self,
              URLFieldButton.fullKeyboardAccess() else { return false }
        let reverse = event.modifierFlags.contains(.shift)
        return moveFocus(from: button, reverse: reverse) || focusPage(reverse)
    }

    func moveFocus(from current: NSButton?, reverse: Bool) -> Bool {
        guard URLFieldButton.fullKeyboardAccess(), let window else { return false }
        layoutSubtreeIfNeeded()
        var buttons = focusButtons
        if reverse { buttons.reverse() }
        let start = current.flatMap { buttons.firstIndex(of: $0) }.map { $0 + 1 } ?? 0
        for button in buttons[start...] where button.isEnabled && !button.isHiddenOrHasHiddenAncestor {
            if window.makeFirstResponder(button), window.firstResponder === button { return true }
        }
        return false
    }
}
