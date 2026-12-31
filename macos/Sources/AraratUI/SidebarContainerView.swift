import AppKit
import AraratKit

private final class ToastView: NSView {
    weak var button: NSView?
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        return hit === button ? hit : nil
    }
}

@MainActor
public enum ToastPresentation {
    public static let linkCopied = "Link copied"
    public static let height: CGFloat = 40

    static func actionButton(_ title: String) -> NSButton {
        let button = NSButton(title: title, target: nil, action: nil)
        button.isBordered = false
        button.contentTintColor = .labelColor
        button.font = .systemFont(ofSize: 12, weight: .semibold)
        return button
    }

    private static let linkIconSize: CGFloat = 14
    private static let linkIconGap: CGFloat = 8
    public static let linkIconSpace = linkIconSize + linkIconGap

    public static func addLinkIcon(to toast: NSView, beside label: NSTextField) -> NSImageView {
        let icon = NSImageView()
        icon.image = NSImage(systemSymbolName: "link", accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: linkIconSize, weight: .regular))
        icon.contentTintColor = .white
        icon.setAccessibilityHidden(true)
        icon.translatesAutoresizingMaskIntoConstraints = false
        toast.addSubview(icon)
        NSLayoutConstraint.activate([
            icon.trailingAnchor.constraint(equalTo: label.leadingAnchor, constant: -linkIconGap),
            icon.centerYAnchor.constraint(equalTo: label.centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: linkIconSize),
            icon.heightAnchor.constraint(equalToConstant: linkIconSize),
        ])
        return icon
    }

    public typealias Post = @MainActor (AnyObject, NSAccessibility.Notification, [NSAccessibility.NotificationUserInfoKey: Any]) -> Void

    public static func announce(_ message: String, from view: NSView?, priority: NSAccessibilityPriorityLevel = .medium,
                                checking: ((String) -> Void)? = nil,
                                post: Post = NSAccessibility.post(element:notification:userInfo:)) {
        checking?(message)
        let target: AnyObject = view?.window ?? NSApplication.shared
        post(target, .announcementRequested, [.announcement: message, .priority: priority.rawValue])
    }
}

@MainActor
public final class SidebarContainerView: NSView {
    private let sidebar: SidebarView
    private let page: NSView
    private let emptyPageHints = EmptyPageHints()
    private let toast = ToastView()
    private let toastLabel = NSTextField(labelWithString: ToastPresentation.linkCopied)
    private lazy var playbackWidth = toastLabel.widthAnchor.constraint(equalToConstant: 0)
    private(set) lazy var toastIcon = ToastPresentation.addLinkIcon(to: toast, beside: toastLabel)
    private let toastUndo = ToastPresentation.actionButton("Undo")
    private var toastAction: (() -> Void)?
    private var toastLabelLeading: NSLayoutConstraint!
    private var toastLabelCenter: NSLayoutConstraint!
    private var toastUndoConstraints: [NSLayoutConstraint] = []
    private var toastGeneration = 0
    public var checkToastAnnouncement: ((String) -> Void)?
    public var pageCard: NSView { page }
    private weak var pageOverlay: NSView?

    override public func accessibilityChildren() -> [Any]? {
        guard let pageOverlay else { return super.accessibilityChildren() }
        return NSAccessibility.unignoredChildren(from: [pageOverlay, toast, findBar, panel].filter { !$0.isHidden })
    }

    public func setPageOverlay(_ overlay: NSView?, in root: NSView? = nil) {
        pageOverlay?.removeFromSuperview()
        pageOverlay = overlay
        if let overlay, let root {
            root.addSubview(overlay, positioned: findBar.superview === root ? .below : .above,
                            relativeTo: findBar.superview === root ? findBar : nil)
            // The floating sidebar overlaps the page and must stay above its veil.
            root.addSubview(panel, positioned: .above, relativeTo: overlay)
            panel.nextResponder = self
            layout()
        } else {
            if panel.superview !== self {
                addSubview(panel, positioned: .above, relativeTo: nil)
                layout()
            }
            guard let overlay else { return }
            overlay.frame = page.frame
            addSubview(overlay, positioned: .below, relativeTo: toast)
        }
    }
    public var checkToastState: (visible: Bool, frame: NSRect, page: NSRect, generation: Int, message: String) {
        ( !toast.isHidden, toast.frame, page.frame, toastGeneration, toastLabel.stringValue )
    }
    public let findBar = FindBarView()
    private var findPageRect: NSRect?
    private let panel = SidebarPanelView()
    public let header = SidebarHeaderView()
    public var onHeaderCommand: ((String) -> Void)?
    private let pageMask = CAShapeLayer()
    private let privateBackdrop = NSView()
    private let privateEmpty = PrivateEmptyView()
    // U26f: a private window is always dark, and a black mask sits behind the page card.
    public var privateWindow = false {
        didSet {
            privateBackdrop.isHidden = !privateWindow
            privateEmpty.isHidden = !(privateWindow && privateEmptyShown)
            updateEmptyPage()
            needsLayout = true
            layoutSubtreeIfNeeded()
        }
    }
    public var privateEmptyShown = false {
        didSet {
            privateEmpty.isHidden = !(privateWindow && privateEmptyShown)
            needsLayout = true
        }
    }
    public var privateMaskVisible: Bool { privateWindow && !privateBackdrop.isHidden }
    public var privateMaskColor: NSColor? { privateBackdrop.layer?.backgroundColor.flatMap { NSColor(cgColor: $0) } }
    public let resizeHandle: SidebarResizeHandle
    private var state = SidebarState()
    private var localMonitor: Any?
    private var shortcutMonitor: Any?
    public var onWorkspaceKeyEquivalent: ((NSEvent) -> Bool)?
    private var shortcutKeys: Set<String> = []
    private var shortcutFlags: NSEvent.ModifierFlags = []
    public func checkShortcutKeys(_ keys: Set<String>, event: NSEvent) {
        header.updateKeys(keys, event: event)
        sidebar.updateShortcutKeys(keys, event: event)
    }
    func handleShortcutEvent(_ event: NSEvent) {
        guard event.window === window else { return }
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if event.type == .flagsChanged && !shortcutFlags.subtracting(flags).isEmpty { shortcutKeys.removeAll() }
        shortcutFlags = flags
        if event.type == .keyDown, let key = event.charactersIgnoringModifiers?.uppercased() { shortcutKeys.insert(key) }
        if event.type == .keyUp, let key = event.charactersIgnoringModifiers?.uppercased() { shortcutKeys.remove(key) }
        checkShortcutKeys(shortcutKeys, event: event)
    }
    private var globalMonitor: Any?
    private var dwellTimer: Timer?
    private var sampling: CADisplayLink?
    private var menuTracking = false
    private var libraryRevealedSidebar = false
    private var maskingTransition = false
    private var motionGeneration = 0
    private var moving = false
    private var stateBeforeFullscreen: SidebarState?
    /// The page card's narrowest width: §7 keeps the card itself unclipped, and the window's minimum follows it.
    private static let minimumPageWidth: CGFloat = 240
    private var growingWindow = false
    public var windowFullscreen = false {
        didSet {
            guard windowFullscreen != oldValue else { return }
            if windowFullscreen {
                stateBeforeFullscreen = state
                state.hideForFullscreen()
            } else if let previous = stateBeforeFullscreen {
                let selection = state.hasSelection
                state = previous
                state.hasSelection = selection
                stateBeforeFullscreen = nil
            }
            needsLayout = true
            layoutSubtreeIfNeeded()
            processPointer()
        }
    }
    public var pageFullscreen = false {
        didSet {
            guard pageFullscreen != oldValue else { return }
            if pageFullscreen {
                stopMonitoring()
                motionGeneration += 1
                moving = false
                maskingTransition = false
                panel.layer?.removeAllAnimations()
                page.layer?.removeAllAnimations()
                emptyPageHints.layer?.removeAllAnimations()
                pageMask.removeAllAnimations()
            }
            updateEmptyPage()
            needsLayout = true
            layoutSubtreeIfNeeded()
            if !pageFullscreen { processPointer() }
        }
    }
    private var windowButtons: SidebarWindowButtons?
    /// The press this view's drag area stored, from its `mouseDown` to its release. The card's
    /// frame, the private backdrop and the gaps between the traffic lights are the drag area; the
    /// buttons, the rows, the sidebar and the page keep their own hits (see `hitTest`).
    private var windowDrag: WindowDrag.Held?
    var pointerLocation: () -> NSPoint = { NSEvent.mouseLocation }
    var clock: () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }
    var applicationActive: () -> Bool = { NSApp.isActive }
    var windowKey: (() -> Bool)?
    var pressedButtons: () -> Int = { NSEvent.pressedMouseButtons }

    public func lookCheckRendering(reduced: Bool? = nil) -> (vibrancy: Bool, glass: Bool, grain: Float, alpha: CGFloat, color: NSColor?) {
        if let reduced { panel.setCheckReduceTransparency(reduced) }
        let glass: Bool
        if #available(macOS 26, *) { glass = panel.subviews.contains { $0 is NSGlassEffectView && !$0.isHidden } }
        else { glass = false }
        return (!panel.vibrancy.isHidden && panel.vibrancy.state == .active, glass, panel.grain.opacity,
                panel.gradient.backgroundColor?.alpha ?? -1, panel.checkDrawnColor)
    }

    // U25d: the half of the page a dragged row is over, in this view's coordinates. Only the
    // zones along the shown split's axis are offered (design S1): left/right for a horizontal
    // split or a lone tab, top/bottom for a vertical one.
    private let paneDrop = PaneDropIndicator(frame: .zero)
    public var onSpaceAccentChanged: ((NSColor) -> Void)? {
        didSet { onSpaceAccentChanged?(sidebar.spaceAccent) }
    }
    public func paneDropHalf(at windowPoint: NSPoint, axis: PaneDropAxis) -> PaneDropHalf? {
        guard page.superview === self, !page.isHiddenOrHasHiddenAncestor, page.bounds.width > 0, page.bounds.height > 0 else { return nil }
        // This view is flipped (y grows downward), so the first half is the one nearer minY.
        let local = convert(windowPoint, from: nil)
        let pageFrame = page.frame
        guard pageFrame.contains(local) else { return nil }
        let vertical = axis == .vertical
        let first = vertical ? local.y < pageFrame.midY : local.x < pageFrame.midX
        let half = vertical
            ? NSRect(x: pageFrame.minX, y: first ? pageFrame.minY : pageFrame.midY, width: pageFrame.width, height: pageFrame.height / 2)
            : NSRect(x: first ? pageFrame.minX : pageFrame.midX, y: pageFrame.minY, width: pageFrame.width / 2, height: pageFrame.height)
        // `first` is the order side: left, or top, before the other half.
        return PaneDropHalf(side: first ? .left : .right, rect: half)
    }

    public func showPaneDrop(_ half: PaneDropHalf?) {
        guard let half else {
            paneDrop.isHidden = true
            return
        }
        paneDrop.frame = half.rect
        if paneDrop.superview !== self { addSubview(paneDrop) }
        paneDrop.isHidden = false
    }

    public var paneDropForCheck: NSRect? { paneDrop.isHidden ? nil : paneDrop.frame }
    public var pageFrameInWindowForCheck: NSRect? {
        guard page.superview === self, !page.isHiddenOrHasHiddenAncestor else { return nil }
        layoutSubtreeIfNeeded()
        // Window coordinates: `paneDropHalf(at:axis:)` converts a window point into the page.
        return page.convert(page.bounds, to: nil)
    }
    public var spaceTintVisible: Bool { !panel.coating.isHidden }
    /// The look the sidebar is previewing while an editor drags, for the look check.
    public var lookPreviewForCheck: Look? { sidebar.lookPreviewForCheck }
    /// The sidebar panel's rect in screen coordinates, for the grain check's capture band.
    public var panelRectForCheck: NSRect? {
        guard let window, panel.superview === self else { return nil }
        return window.convertToScreen(panel.convert(panel.bounds, to: nil))
    }
    public var onPresentationChanged: (() -> Void)?
    public var savedPresentation: WindowPresentation {
        let saved = stateBeforeFullscreen ?? state
        return WindowPresentation(frame: nil, sidebarWidth: Double(resizeHandle.sidebarWidth),
                                  sidebarHidden: saved.mode != .docked)
    }
    public func restorePresentation(_ presentation: WindowPresentation) {
        if let width = presentation.sidebarWidth, width.isFinite {
            resizeHandle.sidebarWidth = min(max(width, SidebarMetrics.minimumWidth), SidebarMetrics.maximumWidth)
        }
        state.restore(hidden: presentation.sidebarHidden)
        needsLayout = true
        layoutSubtreeIfNeeded()
    }

    public var sidebarState: String { state.mode.rawValue }
    /// The Library's own widths (Arc's rail 112, divider 1 and list 304; §7), for the checks.
    public static var libraryWidthsForCheck: (library: CGFloat, rail: CGFloat, divider: CGFloat) {
        (SidebarMetrics.libraryWidth, SidebarMetrics.archiveRailContentWidth, SidebarMetrics.archiveRailDividerWidth)
    }
    /// The screen checks' pointer: one sample with the pointer at a window point and the clock at
    /// `now`, so a hidden sidebar reveals at the window's edge without warping the real pointer.
    public func checkSamplePointer(at windowPoint: NSPoint, now: TimeInterval) {
        pointerLocation = { windowPoint }
        clock = { now }
        processPointer()
    }
    /// p4checks: the state `selectionChanged` keeps, so the create page's own notify can be read.
    public var sidebarHasSelection: Bool { state.hasSelection }
    public var sidebarAnimating: Bool { moving }
    public var sidebarCloseButton: NSButton? { windowButtons?.subviews.first as? NSButton }
    public var hasSidebarLights: Bool { windowButtons?.subviews.count == 3 }
    public var sidebarLightsHidden: Bool { windowButtons?.isHidden == true }
    public var appKitLightsHidden: Bool {
        guard let window else { return false }
        return [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton].allSatisfy {
            window.standardWindowButton($0)?.isHidden == true
        }
    }
    public var appKitLightsVisible: Bool {
        guard let window else { return false }
        return [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton].allSatisfy {
            guard let button = window.standardWindowButton($0) else { return false }
            return !button.isHidden
        }
    }
    override public var isFlipped: Bool { true }

    public init(sidebar: SidebarView, page: NSView) {
        self.sidebar = sidebar
        self.page = page
        let width = sidebar.widthAnchor.constraint(equalToConstant: SidebarMetrics.defaultWidth)
        resizeHandle = SidebarResizeHandle(widthConstraint: width)
        super.init(frame: .zero)
        wantsLayer = true
        layer?.masksToBounds = true
        page.wantsLayer = true
        pageMask.fillRule = .evenOdd
        pageMask.actions = ["path": NSNull()]
        panel.wantsLayer = true
        panel.layer?.cornerCurve = .continuous
        addSubview(page)
        // Chromium owns the card's children and removes them when synchronizing its tabs.
        emptyPageHints.onCreate = { [weak self] in
            guard let self else { return }
            if sidebarState == "hidden" { toggleSidebar() }
            sidebar.showCreateSpace()
        }
        emptyPageHints.wantsLayer = true
        addSubview(emptyPageHints, positioned: .above, relativeTo: page)
        sidebar.onKeyBindingsChanged = { [weak self] in self?.updateEmptyPageHints() }
        updateEmptyPageHints()
        updateEmptyPage()
        privateBackdrop.wantsLayer = true
        privateBackdrop.layer?.backgroundColor = NSColor.black.withAlphaComponent(0.92).cgColor
        privateBackdrop.isHidden = true
        addSubview(privateBackdrop, positioned: .below, relativeTo: page)
        privateEmpty.isHidden = true
        addSubview(privateEmpty)
        toastLabel.font = .systemFont(ofSize: 13, weight: .medium)
        toastLabel.textColor = .white
        toastLabel.translatesAutoresizingMaskIntoConstraints = false
        toast.addSubview(toastLabel)
        toastIcon.isHidden = true
        toastLabelLeading = toastLabel.leadingAnchor.constraint(equalTo: toast.leadingAnchor, constant: 16)
        toastLabelCenter = toastLabel.centerXAnchor.constraint(equalTo: toast.centerXAnchor)
        NSLayoutConstraint.activate([
            toastLabelCenter,
            toastLabel.centerYAnchor.constraint(equalTo: toast.centerYAnchor),
        ])
        toastUndo.translatesAutoresizingMaskIntoConstraints = false
        toastUndo.target = self
        toastUndo.action = #selector(undoToast)
        toast.addSubview(toastUndo)
        toast.button = toastUndo
        toastUndoConstraints = [
            toastUndo.leadingAnchor.constraint(equalTo: toastLabel.trailingAnchor, constant: 12),
            toastUndo.trailingAnchor.constraint(equalTo: toast.trailingAnchor, constant: -12),
            toastUndo.centerYAnchor.constraint(equalTo: toast.centerYAnchor),
        ]
        toast.appearance = NSAppearance(named: .darkAqua)
        toast.wantsLayer = true
        toast.layer?.backgroundColor = NSColor.black.withAlphaComponent(0.85).cgColor
        toast.layer?.cornerRadius = 8
        toast.isHidden = true
        addSubview(toast)
        findBar.isHidden = true
        addSubview(findBar)
        addSubview(panel)
        for view in [sidebar, resizeHandle] {
            view.translatesAutoresizingMaskIntoConstraints = false
            panel.addSubview(view)
        }
        panel.addSubview(header)
        header.menuDelegate = sidebar
        header.keyBindings = { [weak sidebar] in sidebar?.keyBindings ?? [] }
        header.onCommand = { [weak self] command in
            if command == "toggle_sidebar" { self?.toggleSidebar() }
            else { self?.onHeaderCommand?(command) }
        }
        NSLayoutConstraint.activate([
            width,
            sidebar.leadingAnchor.constraint(equalTo: panel.leadingAnchor),
            sidebar.topAnchor.constraint(equalTo: panel.topAnchor),
            sidebar.bottomAnchor.constraint(equalTo: panel.bottomAnchor),
            resizeHandle.leadingAnchor.constraint(equalTo: sidebar.trailingAnchor, constant: -SidebarMetrics.grabInset),
            resizeHandle.widthAnchor.constraint(equalToConstant: SidebarMetrics.grabWidth),
            resizeHandle.topAnchor.constraint(equalTo: panel.topAnchor),
            resizeHandle.bottomAnchor.constraint(equalTo: panel.bottomAnchor),
        ])
        sidebar.onLibraryChanged = { [weak self] open, scroll in
            guard let self else { return }
            if open && self.state.mode == .hidden {
                self.libraryRevealedSidebar = true
                self.state.toggle()
            } else if !open && self.libraryRevealedSidebar {
                self.libraryRevealedSidebar = false
                self.state.toggle()
            }
            self.render(scroll ? .spaceSwitch : open ? .dockShow : .dockHide) {
                self.resizeHandle.libraryWidth = open ? SidebarMetrics.libraryWidth : nil
            }
        }
        sidebar.onLookChanged = { [weak self] from, to, fraction, sampling in
            self?.panel.updateLook(from, to, fraction: fraction, sampling: sampling)
        }
        sidebar.onLinkCopied = { [weak self] in self?.showLinkCopied() }
        paneDrop.accent = sidebar.spaceAccent
        sidebar.onSpaceAccentChanged = { [weak self] accent in
            self?.paneDrop.accent = accent
            self?.onSpaceAccentChanged?(accent)
        }
        sidebar.refreshLook()
        resizeHandle.onWidthChanged = { [weak self] in
            self?.needsLayout = true
            self?.layoutSubtreeIfNeeded()
            self?.onPresentationChanged?()
        }
        resizeHandle.onDrag = { [weak self] x in
            guard let self else { return false }
            var collapsedState = self.state
            guard collapsedState.collapseDrag(pointerX: x) else { return false }
            self.libraryRevealedSidebar = false
            self.resizeHandle.sidebarWidth = SidebarMetrics.minimumWidth
            self.state = collapsedState
            self.render(.dockHide)
            self.updateMonitoring()
            return true
        }
        resizeHandle.widthLimit = { [weak self] in self?.sidebarWidthLimit }
    }

    /// The Library keeps its 417 pt unless the window is too narrow for it and the page's own
    /// minimum (240 pt, §7): then the list gives up the difference. Floating, the panel only has
    /// to stay inside the window's inset.
    private var sidebarWidthLimit: CGFloat {
        state.mode == .docked
            ? max(0, bounds.width - SidebarMetrics.cardInset - Self.minimumPageWidth)
            : max(0, bounds.width - SidebarMetrics.floatingInset * 2)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    public func toggleSidebar() {
        guard !pageFullscreen else { return }
        libraryRevealedSidebar = false
        state.toggle()
        render(state.mode == .docked ? .dockShow : .dockHide)
        processPointer()
    }

    override public func hitTest(_ point: NSPoint) -> NSView? {
        if WindowChrome.button(at: point, in: self) != nil { return self }
        guard let hit = super.hitTest(point) else { return nil }
        // P4: the traffic lights' own row, the frame around the page card and a private
        // window's black backdrop behind the card are the window's title bar, so a press in
        // their gaps moves the window (2026-11-15, the owner's hands-on session). The buttons,
        // rows, the sidebar and the page keep their own hits.
        if hit === windowButtons || hit === privateBackdrop { return self }
        return hit
    }

    override public func mouseDown(with event: NSEvent) {
        if WindowChrome.pressButton(with: event, in: self) { return }
        windowDrag = WindowDrag.Held(in: self, with: event)
    }

    override public func mouseDragged(with event: NSEvent) {
        windowDrag?.dragged(to: WindowDrag.screenPoint(of: event, in: self))
    }

    override public func mouseUp(with event: NSEvent) {
        windowDrag?.released(at: WindowDrag.screenPoint(of: event, in: self))
        windowDrag = nil
    }

    /// The press that activates a background window drags it too, as a title bar's does; a press
    /// on the card's frame or the private backdrop resolves to this view (see `hitTest`).
    override public func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    // AppKit's title-strip drag must not run beside WindowDrag's stored-press drag.
    override public var mouseDownCanMoveWindow: Bool { false }

    // MARK: P4 item 1 check seams

    /// A window point in the header's gap between the traffic lights and the first button (the
    /// header starts its buttons at 80 pt).
    public func checkHeaderGapPoint() -> NSPoint {
        let lightsRight = windowButtons.map { $0.frame.maxX } ?? 72.5
        return convert(NSPoint(x: (lightsRight + 80) / 2, y: 24), to: nil)
    }

    /// A window point in the strip above the page card: the card sits 10 pt inside the window.
    public func checkAboveCardPoint() -> NSPoint {
        convert(NSPoint(x: bounds.midX, y: SidebarMetrics.cardInset / 2), to: nil)
    }

    /// The four views that own a drag area (the container for the card's frame, the sidebar and
    /// the header for their empty areas, the list for the space below its last row), the
    /// traffic lights' own row, or the class of whatever else the press reaches.
    public func checkPressTarget(at windowPoint: NSPoint) -> String {
        let local = convert(windowPoint, from: nil)
        let point = superview.map { convert(local, to: $0) } ?? local
        guard let hit = hitTest(point) else { return "none" }
        if hit === self { return "frame" }
        if hit === sidebar { return "sidebar" }
        if hit === header { return "header" }
        if hit === windowButtons { return "lights" }
        if hit is SidebarScrollView { return "list" }
        return String(describing: type(of: hit))
    }

    public func selectionChanged() {
        let work = SpaceWheelWork()
        defer { work?.end("selection") }
        state.hasSelection = sidebar.selectedRowID != nil && !sidebar.createSpaceOpen
        updateEmptyPage()
        processPointer()
    }

    private func updateEmptyPage() {
        let showsCard = sidebar.selectedRowID == nil && !privateWindow && !pageFullscreen
        emptyPageHints.showNoSpaces(archive: privateWindow ? nil : sidebar.noSpaceArchive, bindings: sidebar.keyBindings)
        emptyPageHints.isHidden = !showsCard || sidebar.createSpaceOpen
        effectiveAppearance.performAsCurrentDrawingAppearance {
            page.layer?.backgroundColor = showsCard ? EmptyPageHints.cardFill(for: effectiveAppearance).cgColor : nil
        }
        page.layer?.cornerRadius = showsCard ? SidebarMetrics.cornerRadius : 0
    }

    private func updateEmptyPageHints() {
        emptyPageHints.update(bindings: sidebar.keyBindings)
    }

    public var checkEmptyCardVisible: Bool {
        emptyPageHints.window != nil && !emptyPageHints.isHiddenOrHasHiddenAncestor
    }

    public func showLinkCopied() {
        showToast(ToastPresentation.linkCopied, seconds: 2, action: nil, showsLinkIcon: true)
    }

    /// U26e pass 4: the same host for one more message ("Screenshot copied"), without Undo.
    public func showToast(_ message: String) {
        showToast(message, seconds: 2, action: nil)
    }

    public func showPlaybackNotice(_ message: String) {
        showToast(message, seconds: 5, action: nil, wraps: true)
    }

    package var checkPlaybackNoticeFits: Bool {
        let size = toastLabel.cell?.cellSize(forBounds: toastLabel.bounds) ?? .zero
        return size.height > 0 && size.height <= toastLabel.bounds.height + 1 &&
            toast.bounds.contains(toastLabel.frame)
    }

    public func showTabsCleared(archived: Bool = false, undo: @escaping () -> Void) {
        showToast(archived ? "Tabs archived" : "Tabs cleared", seconds: 5, action: undo)
    }

    @objc private func undoToast() {
        let action = toastAction
        toastAction = nil
        toastGeneration += 1
        toast.isHidden = true
        action?()
    }

    public func checkUndoToast() { toastUndo.performClick(nil) }

    public func dismissTabsCleared() {
        guard toastAction != nil else { return }
        toastAction = nil
        toastGeneration += 1
        toast.isHidden = true
    }

    public func checkToastHits() -> (labelPasses: Bool, undoReceives: Bool) {
        layoutSubtreeIfNeeded()
        let labelPoint = convert(NSPoint(x: toastLabel.bounds.midX, y: toastLabel.bounds.midY), from: toastLabel)
        let labelHit = hitTest(convert(labelPoint, to: superview))
        let buttonPoint = convert(NSPoint(x: toastUndo.bounds.midX, y: toastUndo.bounds.midY), from: toastUndo)
        let buttonHit = hitTest(convert(buttonPoint, to: superview))
        return (labelHit === page || labelHit?.isDescendant(of: page) == true, !toastUndo.isHidden && buttonHit === toastUndo)
    }

    private func showToast(_ message: String, seconds: TimeInterval, action: (() -> Void)?, showsLinkIcon: Bool = false,
                           wraps: Bool = false) {
        toastAction = action
        toastLabel.stringValue = message
        if playbackWidth.isActive != wraps {
            playbackWidth.isActive = wraps
            toastLabel.cell?.usesSingleLineMode = !wraps
            toastLabel.maximumNumberOfLines = wraps ? 0 : 1
            toastLabel.lineBreakMode = wraps ? .byWordWrapping : .byClipping
            toastLabel.alignment = wraps ? .center : .natural
            if !wraps { toastLabel.preferredMaxLayoutWidth = 0 }
        }
        toastIcon.isHidden = !showsLinkIcon
        toastLabelCenter.constant = showsLinkIcon ? ToastPresentation.linkIconSpace / 2 : 0
        toastUndo.isHidden = action == nil
        NSLayoutConstraint.deactivate(toastUndoConstraints)
        toastLabelCenter.isActive = action == nil
        toastLabelLeading.isActive = action != nil
        if action != nil { NSLayoutConstraint.activate(toastUndoConstraints) }
        toastGeneration += 1
        let generation = toastGeneration
        toast.layer?.removeAllAnimations()
        toast.alphaValue = 1
        toast.isHidden = false
        needsLayout = true
        layoutSubtreeIfNeeded()
        if !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            toast.alphaValue = 0
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.16
                toast.animator().alphaValue = 1
            }
        }
        let announcement = action == nil ? message : "\(message). Undo available."
        ToastPresentation.announce(announcement, from: toast, checking: checkToastAnnouncement)
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
            guard let self, self.toastGeneration == generation else { return }
            self.toastAction = nil
            if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion { self.toast.isHidden = true; return }
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.16
                self.toast.animator().alphaValue = 0
            } completionHandler: { [weak self] in
                DispatchQueue.main.async {
                    guard let self, self.toastGeneration == generation else { return }
                    self.toast.isHidden = true
                }
            }
        }
    }

    private func layoutToast() {
        if playbackWidth.isActive {
            let width = min(448, max(48, floor((page.frame.width - 32) / 8) * 8),
                            ceil((toastLabel.attributedStringValue.size().width + 40) / 8) * 8)
            if toastLabel.preferredMaxLayoutWidth != width - 32 {
                playbackWidth.constant = width - 32
                toastLabel.preferredMaxLayoutWidth = width - 32
            }
            let height = max(ToastPresentation.height, ceil((toastLabel.intrinsicContentSize.height + 20) / 8) * 8)
            toast.frame = NSRect(x: page.frame.midX - width / 2, y: page.frame.maxY - height - 16,
                                 width: width, height: height)
            return
        }
        // U26d part 2 sizes an Undo toast at 200 pt; U26e pass 4 lets the text set the width,
        // on the 8 pt grid, with the Undo button's extra room when it is shown.
        let text = toastLabel.fittingSize.width
        let minimum: CGFloat = toastUndo.isHidden ? 144 : 200
        let extra: CGFloat = toastUndo.isHidden ? 32 + (toastIcon.isHidden ? 0 : ToastPresentation.linkIconSpace) : 88
        let width = max(minimum, ceil((text + extra) / 8) * 8)
        toast.frame = NSRect(x: page.frame.midX - width / 2, y: page.frame.maxY - ToastPresentation.height - 16,
                            width: width, height: ToastPresentation.height)
    }

    override public func layout() {
        let work = SpaceWheelWork()
        defer { work?.end("container-layout") }
        super.layout()
        privateBackdrop.frame = bounds
        if pageFullscreen {
            panel.isHidden = true
            page.frame = bounds
            layoutPageOverlay()
            privateEmpty.frame = page.frame
            page.layer?.mask = nil
            layoutToast()
            layoutFindBar()
            return
        }
        panel.isHidden = false
        resizeHandle.applyWidthLimit()
        let width = resizeHandle.displayedWidth
        let docked = state.mode == .docked
        let floating = state.mode == .floating
        let x: CGFloat = docked ? 0 : floating ? SidebarMetrics.floatingInset : -width
        let inset: CGFloat = docked ? 0 : SidebarMetrics.floatingInset
        let panelFrame = NSRect(x: x, y: inset, width: width, height: max(0, bounds.height - inset * 2))
        panel.frame = panel.superview?.convert(panelFrame, from: self) ?? panelFrame
        windowButtons?.frame.origin = NSPoint(x: WindowChrome.leading, y: panel.bounds.height - 30.5)
        header.frame = NSRect(x: 0, y: panel.bounds.height - 36, width: width, height: 24)
        let pageX: CGFloat = docked ? width : SidebarMetrics.cardInset
        page.frame = NSRect(x: pageX, y: SidebarMetrics.cardInset,
                            width: max(0, bounds.width - pageX - SidebarMetrics.cardInset),
                            height: max(0, bounds.height - SidebarMetrics.cardInset * 2))
        layoutPageOverlay()
        emptyPageHints.frame = page.frame
        privateEmpty.frame = page.frame
        layoutToast()
        layoutFindBar()
        panel.layer?.cornerRadius = docked ? 0 : SidebarMetrics.cornerRadius
        panel.layer?.masksToBounds = !docked
        panel.layer?.borderWidth = docked ? 0 : SidebarMetrics.borderWidth
        page.layer?.mask = floating || maskingTransition ? pageMask : nil
        let path = CGMutablePath()
        path.addRect(page.bounds)
        path.addRect(convert(panelFrame, to: page))
        pageMask.path = path
        panel.setAccessibilityHidden(state.mode == .hidden)
        windowButtons?.sidebarHidden = state.mode == .hidden && !moving
        windowButtons?.isHidden = window?.styleMask.contains(.fullScreen) == true || windowButtons?.sidebarHidden == true
        if let window { WindowChrome.layout(window: window, lights: windowButtons) }
        updateBorder()
        updateWindowMinimumWidth()
    }

    /// Docked, the card starts at the sidebar's edge and ends at the card inset; hidden or floating, it sits at
    /// the card inset on both sides, so the sidebar's own width does not count (architecture §7).
    /// While the Library is open the minimum follows the user's own width: the Library's width
    /// gives way to it (the list clamps) rather than growing the window.
    private var minimumWindowWidth: CGFloat {
        let sidebarWidth = resizeHandle.libraryWidth == nil ? resizeHandle.displayedWidth : resizeHandle.sidebarWidth
        return state.mode == .docked
            ? sidebarWidth + SidebarMetrics.cardInset + Self.minimumPageWidth
            : Self.minimumPageWidth + SidebarMetrics.cardInset * 2
    }

    private func updateWindowMinimumWidth() {
        guard let window, let content = window.contentView else { return }
        let minimum = minimumWindowWidth
        if window.contentMinSize.width != minimum {
            window.contentMinSize = NSSize(width: minimum, height: window.contentMinSize.height)
        }
        // The window cannot shrink below the rule, but a sidebar widened (or shown) past it has to grow it.
        guard content.bounds.width < minimum, content.bounds.height > 0, !growingWindow else { return }
        growingWindow = true
        window.setContentSize(NSSize(width: minimum, height: content.bounds.height))
        growingWindow = false
        needsLayout = true
    }

    private func layoutPageOverlay() {
        guard let overlay = pageOverlay, let parent = overlay.superview else { return }
        overlay.frame = parent.convert(page.frame, from: self)
    }

    private func layoutFindBar() {
        let rect = findPageRect.map { convert($0, from: page) } ?? page.frame
        let frame = FindBarView.frame(in: rect, flipped: isFlipped)
        findBar.frame = findBar.superview.map { $0.convert(frame, from: self) } ?? frame
    }

    public func placeFindBarAbovePage(in root: NSView) {
        if findBar.superview !== root || root.subviews.last !== findBar {
            root.addSubview(findBar, positioned: .above, relativeTo: nil)
        }
        layoutFindBar()
    }

    public func setFindPageRect(_ rect: NSRect) {
        findPageRect = rect
        layoutFindBar()
    }

    override public func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateBorder()
        updateEmptyPage()
    }

    private func updateBorder() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            panel.layer?.borderColor = NSColor.white.withAlphaComponent(SidebarMetrics.borderAlpha).cgColor
        }
    }

    private enum Motion { case dockShow, dockHide, floatingShow, floatingHide, spaceSwitch }

    var reduceMotion: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    private func render(_ motion: Motion, changes: () -> Void = {}) {
        defer { onPresentationChanged?() }
        moving = true
        motionGeneration += 1
        let generation = motionGeneration
        maskingTransition = page.layer?.mask != nil || state.mode == .floating
        CATransaction.begin()
        CATransaction.setCompletionBlock { [weak self] in
            Task { @MainActor in
                guard let self, self.motionGeneration == generation else { return }
                self.finishMotion(scrolling: motion == .spaceSwitch)
            }
        }
        defer { CATransaction.commit() }
        let oldMaskPath = (pageMask.presentation() as? CAShapeLayer)?.path ?? pageMask.path
        let views = [panel as NSView, page, emptyPageHints]
        let old = views.map { ($0.layer?.presentation() ?? $0.layer).map { ($0.position, $0.bounds) } }
        changes()
        layout()
        if (motion == .floatingShow || motion == .floatingHide) && reduceMotion() {
            pageMask.removeAnimation(forKey: "sidebar.mask")
            for view in views {
                view.layer?.removeAnimation(forKey: "sidebar.position")
                view.layer?.removeAnimation(forKey: "sidebar.bounds")
            }
            windowButtons?.layer?.removeAnimation(forKey: "sidebar.lights")
            return
        }
        if let lights = windowButtons, let layer = lights.layer {
            let previous = layer.presentation()?.opacity ?? 1
            layer.removeAnimation(forKey: "sidebar.lights")
            if motion != .spaceSwitch {
                let fade = CABasicAnimation(keyPath: "opacity")
                fade.fromValue = previous
                fade.toValue = state.mode == .hidden ? 0 : 1
                fade.duration = motion == .dockShow || motion == .floatingShow ? SidebarMetrics.dockShowDuration
                    : motion == .dockHide ? SidebarMetrics.dockHideDuration : SidebarMetrics.floatingHideDuration
                fade.timingFunction = SidebarMetrics.easeOutCubic
                fade.fillMode = .forwards
                fade.isRemovedOnCompletion = false
                layer.add(fade, forKey: "sidebar.lights")
            }
        }
        pageMask.removeAnimation(forKey: "sidebar.mask")
        for (view, previous) in zip(views, old) {
            guard let layer = view.layer, let previous else { continue }
            layer.removeAnimation(forKey: "sidebar.position")
            layer.removeAnimation(forKey: "sidebar.bounds")
            for (key, from, to) in [("position", NSValue(point: previous.0), NSValue(point: layer.position)),
                                    ("bounds", NSValue(rect: previous.1), NSValue(rect: layer.bounds))] {
                let animation: CABasicAnimation
                if motion == .floatingShow || motion == .spaceSwitch {
                    let spring = CASpringAnimation(keyPath: key)
                    let omega = 2 * CGFloat.pi / (motion == .spaceSwitch ? SidebarMetrics.spaceSwitchResponse : SidebarMetrics.floatingResponse)
                    spring.mass = 1
                    spring.stiffness = omega * omega
                    spring.damping = 2 * (motion == .spaceSwitch ? SidebarMetrics.spaceSwitchDamping : SidebarMetrics.floatingDamping) * omega
                    spring.duration = spring.settlingDuration
                    animation = spring
                } else {
                    animation = CABasicAnimation(keyPath: key)
                    animation.duration = motion == .dockShow ? SidebarMetrics.dockShowDuration
                        : motion == .dockHide ? SidebarMetrics.dockHideDuration : SidebarMetrics.floatingHideDuration
                    animation.timingFunction = SidebarMetrics.easeOutCubic
                }
                animation.fromValue = from
                animation.toValue = to
                layer.add(animation, forKey: "sidebar.\(key)")
                if view === panel, key == "bounds", let oldMaskPath {
                    let maskAnimation = animation.copy() as! CABasicAnimation
                    maskAnimation.keyPath = "path"
                    maskAnimation.fromValue = oldMaskPath
                    maskAnimation.toValue = pageMask.path
                    pageMask.add(maskAnimation, forKey: "sidebar.mask")
                }
            }
        }
    }

    func finishMotion(scrolling: Bool = false) {
        moving = false
        windowButtons?.layer?.removeAnimation(forKey: "sidebar.lights")
        maskingTransition = false
        layout()
        if !scrolling { sidebar.libraryDidLand() }
    }

    override public func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        stopMonitoring()
        if let shortcutMonitor { NSEvent.removeMonitor(shortcutMonitor); self.shortcutMonitor = nil }
        shortcutKeys.removeAll()
        shortcutFlags = []
        NotificationCenter.default.removeObserver(self)
        let previousWindow = windowButtons?.browserWindow
        windowButtons?.removeFromSuperview()
        windowButtons = nil
        (previousWindow as? BrowserWindow)?.sidebarLights = nil
        if let previousWindow { WindowChrome.layout(window: previousWindow, lights: nil) }
        guard let window else { return }
        shortcutMonitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp, .flagsChanged]) { [weak self] event in
            let handled = MainActor.assumeIsolated {
                guard let self else { return false }
                if event.type == .keyDown, event.window === self.window,
                   self.onWorkspaceKeyEquivalent?(event) == true { return true }
                self.handleShortcutEvent(event)
                return false
            }
            return handled ? nil : event
        }
        let buttons = SidebarWindowButtons(window: window)
        windowButtons = buttons
        panel.addSubview(buttons)
        (window as? BrowserWindow)?.sidebarLights = buttons
        WindowChrome.layout(window: window, lights: buttons)
        window.acceptsMouseMovedEvents = true
        for name in [NSApplication.didBecomeActiveNotification, NSApplication.didResignActiveNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(contextChanged), name: name, object: nil)
        }
        for name in [NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification, NSWindow.didMoveNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(contextChanged), name: name, object: window)
        }
        for name in [NSWindow.didEnterFullScreenNotification, NSWindow.didExitFullScreenNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(chromeChanged), name: name, object: window)
        }
        NotificationCenter.default.addObserver(self, selector: #selector(windowClosed), name: NSWindow.willCloseNotification, object: window)
        for name in [NSMenu.didBeginTrackingNotification, NSMenu.didEndTrackingNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(menuChanged(_:)), name: name, object: nil)
        }
        updateWindowMinimumWidth()
        contextChanged()
    }

    @objc private func chromeChanged() {
        if let window { WindowChrome.layout(window: window, lights: windowButtons) }
    }

    @objc private func menuChanged(_ notification: Notification) {
        guard let menu = notification.object as? NSMenu, menu.delegate === sidebar else { return }
        menuTracking = notification.name == NSMenu.didBeginTrackingNotification
        sidebar.tooltip.menuTracking = menuTracking
        if !menuTracking { sidebar.refreshPointer() }
        processPointer()
    }

    override public func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.activeInKeyWindow, .mouseMoved, .mouseEnteredAndExited, .inVisibleRect], owner: self))
    }

    override public func mouseMoved(with event: NSEvent) { processPointer() }
    override public func mouseEntered(with event: NSEvent) { processPointer() }
    override public func mouseExited(with event: NSEvent) { processPointer() }

    @objc private func contextChanged() {
        let active = applicationActive()
        if !(windowKey?() ?? (window?.isKeyWindow == true)) || !active {
            shortcutKeys.removeAll()
            shortcutFlags = []
            header.clearKeys()
            sidebar.clearShortcutKeys()
        }
        processPointer()
    }
    @objc private func windowClosed() {
        stopMonitoring()
        if let shortcutMonitor { NSEvent.removeMonitor(shortcutMonitor); self.shortcutMonitor = nil }
        NotificationCenter.default.removeObserver(self)
    }

    @objc private func samplePointer() {
        processPointer()
    }

    public func samplePointerForCheck() { processPointer() }

    func processPointer() {
        guard !pageFullscreen else { return }
        guard let window else { return }
        let old = state.mode
        state.update(pointer: pointerLocation(), now: clock(),
                     window: window.frame, width: resizeHandle.displayedWidth, active: applicationActive(), key: windowKey?() ?? window.isKeyWindow,
                     interacting: menuTracking || pressedButtons() != 0 || sidebar.libraryOpen)
        if state.mode != old { render(state.mode == .floating ? .floatingShow : .floatingHide) }
        updateMonitoring()
    }

    private func updateMonitoring() {
        let enabled = (windowKey?() ?? (window?.isKeyWindow == true)) && applicationActive() && state.hasSelection
        if enabled && state.mode == .hidden {
            sampling?.invalidate()
            sampling = nil
            if localMonitor == nil {
                localMonitor = NSEvent.addLocalMonitorForEvents(matching: .mouseMoved) { [weak self] event in
                    self?.processPointer()
                    return event
                }
                globalMonitor = NSEvent.addGlobalMonitorForEvents(matching: .mouseMoved) { [weak self] _ in
                    MainActor.assumeIsolated { self?.processPointer() }
                }
            }
            if let start = state.dwellStartedAt, dwellTimer == nil {
                let delay = max(0, start + SidebarMetrics.revealDwell - clock())
                let timer = Timer(timeInterval: delay, repeats: false) { [weak self] _ in
                    MainActor.assumeIsolated {
                        self?.dwellTimer = nil
                        self?.processPointer()
                    }
                }
                dwellTimer = timer
                RunLoop.main.add(timer, forMode: .common)
            } else if state.dwellStartedAt == nil {
                dwellTimer?.invalidate()
                dwellTimer = nil
            }
        } else {
            if let localMonitor { NSEvent.removeMonitor(localMonitor) }
            if let globalMonitor { NSEvent.removeMonitor(globalMonitor) }
            localMonitor = nil
            globalMonitor = nil
            dwellTimer?.invalidate()
            dwellTimer = nil
            if enabled && state.mode == .floating {
                if sampling == nil {
                    sampling = displayLink(target: self, selector: #selector(samplePointer))
                    sampling?.add(to: .main, forMode: .common)
                }
            } else {
                sampling?.invalidate()
                sampling = nil
            }
        }
    }

    private func stopMonitoring() {
        if let localMonitor { NSEvent.removeMonitor(localMonitor) }
        if let globalMonitor { NSEvent.removeMonitor(globalMonitor) }
        localMonitor = nil
        globalMonitor = nil
        dwellTimer?.invalidate()
        dwellTimer = nil
        sampling?.invalidate()
        sampling = nil
    }
}
