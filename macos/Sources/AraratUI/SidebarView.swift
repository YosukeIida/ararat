// Folder drag motion adapted from Yab's ColumnDrag.swift and ColumnMotion.swift
// (Copyright 2026 Serafim Korablev). Apache-2.0, see third_party/yab/LICENSE.
// Uses AppKit row layers and drag-local previews of the core outline.
import AppKit
import AraratKit
import SwiftUI

private final class HistoryCardView: NSView {
    private static let fill = NSColor(name: nil) { appearance in
        appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            ? NSColor(srgbRed: 59 / 255, green: 57 / 255, blue: 68 / 255, alpha: 1)
            : .white
    }

    override var wantsUpdateLayer: Bool { true }
    override func updateLayer() { layer?.backgroundColor = Self.fill.cgColor }
}

@MainActor
public final class SidebarView: NSView {
    public var onEditURL: (() -> Void)?
    public var onLinkCopied: (() -> Void)?
    public var onRetryHistory: (() -> Void)?
    public var onDismissHistory: (() -> Void)?
    let historyBanner: NSView = HistoryCardView()
    private let historyTextColumn = NSStackView()
    private let historyTitle = NSTextField(wrappingLabelWithString: "History not fully deleted")
    private let historyRetryButton = NSButton()
    private let historyDismissButton = NSButton()
    private static let historyWarningTint = NSColor(name: nil) { appearance in
        appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            ? NSColor(srgbRed: 1, green: 179 / 255, blue: 64 / 255, alpha: 1)
            : NSColor(srgbRed: 178 / 255, green: 80 / 255, blue: 0, alpha: 1)
    }
    var historyFailureVisible: Bool { !historyBanner.isHidden }
    public var checkHistoryVisible: Bool { !historyBanner.isHidden }
    public var checkHistoryContext: (space: String?, profileID: String?, profile: String?, message: String) {
        (snapshotSpace?.id, snapshotSpace?.profileKey, snapshotSpace?.profileName, historyTitle.stringValue)
    }
    public var checkHistoryAnnouncement: ((String) -> Void)?
    public func checkClickCopyLink() { copyLinkButton.performClick(nil) }
    public func checkClickHistoryRetry() { historyRetryButton.performClick(nil) }
    public func checkClickHistoryDismiss() { historyDismissButton.performClick(nil) }
    public func checkCopyMenu(row: Row) -> Bool {
        let item = copyItem(row)
        guard item.isEnabled, let action = item.action else { return false }
        return NSApp.sendAction(action, to: item.target, from: item)
    }
    private let copyLinkButton = URLFieldButton(role: .copyLink)
    private var historySession: WorkspaceSession?
    private var historyObserver: NSObjectProtocol?
    public var onRenameSpace: ((String, String, @escaping (Bool) -> Void) -> Void)?
    public var onDeleteSpace: ((String) -> Void)?
    public var onSpaceSettings: ((String) -> Void)?
    public var lookSettings: SettingsModel?
    private var spaceRenameField: SidebarRenameField?
    private let dockLookPopover = NSPopover()
    private var dockLookEditor: LookEditorModel?
    public var onCreateSpace: ((String, String?) -> Void)?
    var noSpaceArchive: Bool? {
        snapshot.spaces.isEmpty && !snapshot.profiles.isEmpty ? snapshot.hasArchivedItems : nil
    }
    public var onCreatePageChanged: (() -> Void)?
    private(set) public var createSpaceOpen = false
    private var tabForNewSpace: String?
    private let creation = CreateSpaceView(frame: .zero)
    private let plusButton = SidebarDockButton()
    let newSpaceMenu = NSMenu()
    private var scrollPageIndex: Int { libraryOpen ? -1 : createSpaceOpen ? snapshot.spaces.count : spaceIndex }
    public var onItemEdit: ((SidebarItemEdit, @escaping (WorkspaceSnapshot?) -> Void) -> Void)?
    var resolvePinnedPageURL: ((String, @escaping WorkspaceAdapter.Completion<String?>) -> Void)?
    public var confirmFolderDeletion: ((Row, @escaping (Bool) -> Void) -> Void)?
    public var pasteboard: NSPasteboard = .general
    private(set) var renamingID: String?
    private var renameGeneration = 0
    private let deferredFocus = DeferredWindowFocus()
    public var onSelect: ((Row) -> Void)?
    public var onClose: ((String) -> Void)?
    public var onCloseSelected: (() -> Void)?
    public var onArchive: ((String) -> Void)?
    public var onArchiveTabsBelow: ((String, String) -> Void)?
    public var onRemoveFavorite: ((String) -> Void)?
    private var requestedCloses: Set<String> = []

    public func expectRowClose(id: String) { requestedCloses.insert(id) }
    let tooltip = SidebarTooltip()
    public func captureRowPointerState(id: String, pressed: Bool, capture: () -> Bool) -> Bool {
        rowViews[id]?.capturePointerState(pressed: pressed, capture: capture) ?? false
    }

    public func checkClosePressed(id: String) -> Bool {
        guard let row = rowViews[id] else { return false }
        return row.shortcutPressed && !row.closeButton.isHidden
    }
    func clearShortcutKeys() {
        tooltip.clearPressed()
        rowViews.values.forEach { $0.shortcutPressed = false }
    }
    func updateShortcutKeys(_ keys: Set<String>, event: NSEvent) {
        tooltip.pressedKeys = keys
        tooltip.flagsChanged(with: event)
        let key = keyBindings.first(where: { $0.command == "close_tab" })?.key
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let pressed = key.map {
            flags.contains(.command) == $0.command && flags.contains(.shift) == $0.shift &&
            flags.contains(.control) == $0.control && flags.contains(.option) == $0.option &&
            keys.contains(SidebarTooltip.caps(for: $0).last ?? "")
        } ?? false
        for row in rowViews.values {
            row.shortcutPressed = row.row.id == selectedRowID && pressed
        }
    }
    private var clickMonitor: Any?
    var removeClickMonitor: (Any) -> Void = NSEvent.removeMonitor
    public var onRestore: ((String) -> Void)?
    public var onClearArchive: (() -> Void)?
    public var onArchiveDelete: ((String) -> Void)?
    var onLibraryChanged: ((Bool, Bool) -> Void)?
    private(set) public var libraryOpen = false
    private var libraryNeedsFocus = false
    private let library = LibraryView(frame: .zero)
    let libraryButton = DownloadsButton()
    private var downloadsModel: DownloadsModel?
    private var downloadsHoverFired = false
    var downloadsPopover: DownloadsPopover?
    public var checkLibraryButtonFrame: NSRect { convert(libraryButton.bounds, from: libraryButton) }
    private var refusedDockIndex: Int?
    var dockCursor: (Bool) -> Void = { refused in (refused ? NSCursor.operationNotAllowed : NSCursor.arrow).set() }
    public private(set) var libraryOpenFraction: CGFloat = 0
    private var mainColumn: NSStackView!
    package var libraryPage: String { library.page.rawValue }
    public var onShowSpace: ((String) -> Void)?

    var onLookChanged: ((Look?, Look?, Double, Bool) -> Void)?
    var onSpaceAccentChanged: ((NSColor) -> Void)?
    private(set) var spaceAccent = SpaceAccent.teal
    func refreshRowColors() {
        workCountsForCheck?.rowColorPasses += 1
        for row in rowViews.values {
            row.refreshForeground()
            row.refreshUnreadAccent()
        }
        for row in noTabsRows.values { row.refreshForeground() }
        for tile in favoriteTiles.values { tile.refreshForeground() }
        refreshBottomGlyphs()
        for case let cell as SpaceDockButton in dock.subviews { cell.refreshGlyph() }
        dragCopyView?.refreshForeground()
        for preview in scrollPreviews { preview.refreshRowColors() }
    }

    func refreshAccentColors() {
        urlField.refreshFocusColor()
        copyLinkButton.refreshFocusColor()
        siteControlsButton.refreshFocusColor()
        pullIndicator.refreshAccent()
        libraryButton.refreshAccent()
    }
    var wheelMotionTrace = SpaceWheelMotionTrace.enabled ? SpaceWheelMotionTrace() : nil
    var wheelDrawnRow: SpaceWheelDrawnRow?
    private(set) var lookSampling: CADisplayLink?
    private enum SpaceTitleWait {
        case movement(from: Double)
        case display(target: CFTimeInterval)
    }
    private var spaceTitleWait: SpaceTitleWait?
    private var pendingTitleRefresh: (() -> Void)?
    var spaceReduceMotion = { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
    private var libraryLookSpaceID: String?
    private var creationLookSpaceID: String?

    private var lookPreview: (spaceID: String, look: Look?)?
    private let shortcutMenus = NSHashTable<NSMenu>.weakObjects()
    var onKeyBindingsChanged: (() -> Void)?
    public var keyBindings = defaultKeyBindings() {
        didSet {
            for menu in shortcutMenus.allObjects { KeyBindingsModel.apply(keyBindings, to: menu) }
            let caps = closeCaps
            for view in rowViews.values { view.closeCaps = caps }
            onKeyBindingsChanged?()
        }
    }

    // The ⌘W caps follow the close_tab binding; the Shortcuts pane can rebind it.
    private var closeCaps: [String] {
        // The effective key: a cleared or conflicting binding has none, and then no caps.
        guard let binding = keyBindings.first(where: { $0.command == "close_tab" }),
              let key = binding.key else { return [] }
        return SidebarTooltip.caps(for: key)
    }

    public var onMove: ((String, String, Int, Bool, @escaping (WorkspaceSnapshot?) -> Void) -> Void)?
    var onFolderDragRows: ((String, @escaping ([Row]) -> Void) -> Void)?
    // U25d: the segment menu's commands, the page-half drop and its indicator. `onMakeSplit`
    // answers with the result, or nil for a refused drop, which sends the copy back.
    public var onPaneCommand: ((PaneCommand, String) -> Void)?
    public var onMakeSplit: ((String, String, SplitSide, @escaping (WorkspaceSnapshot?) -> Void) -> Void)?
    // The shown split's axis (nil: no split), so Move's words and the drop zones follow it.
    public var splitIsVertical: ((String) -> Bool?)?
    // The page halves a row can be dropped on (a window point in, the half in container
    // coordinates out); nil while nothing is on the page.
    public var pageHalfAt: ((NSPoint, PaneDropAxis) -> PaneDropHalf?)?
    public var showPaneDrop: ((PaneDropHalf?) -> Void)?
    // A private window takes no split from a drop (U26f: its workspace has one Today list and
    // the page is not the sidebar's surface there); the copy springs back like a refused drop.
    // The flag itself is `privateWindow` below (U26f's declaration, shared by every private mode).
    // The tab that was showing when the drag began, and the half the pointer is over now.
    private var dragShownPane: String?
    private var dragShownRow: Row?
    private var dragShownVertical = false
    private(set) var drag: SidebarDragState?
    private(set) var dropTarget = SidebarDrop.refused
    private(set) var dragCopyView: SidebarRowView?
    private(set) var dragSettling = false
    let dropIndicator = CAShapeLayer()
    var dragClock: () -> TimeInterval = CACurrentMediaTime
    var dragReduceMotion: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
    private var dragTimer: Timer?
    private(set) var dragEventMonitor: Any?
    private var dragEndObservers: [NSObjectProtocol] = []
    private var dragLastTick: TimeInterval = 0
    private var dragFavoriteIndex: Int?
    private var dragGeneration = 0
    private var dragFolderLayout = false
    private var snapshot: WorkspaceSnapshot
    private var spaceIndex = 0
    private var spaceListOrigins: [String: CGFloat] = [:]
    private var selectedID: String?
    public var focusedPane: (id: String, url: String)?

    public let spaceNameRow = SidebarSpaceNameRow(frame: .zero)
    let urlField = URLFieldBackgroundButton()
    private let host = NSTextField(labelWithString: "")
    private let placeholder = NSTextField(labelWithString: URLFieldContent.placeholderText)
    private var hostClip: URLFieldTextClipView!
    private let gearIcon = URLFieldGlyphView()
    private let privateBadgeGlyph = URLFieldGlyphView()
    private var privateBadgeLeading: NSLayoutConstraint!
    private var gearLeadingDefault: NSLayoutConstraint!
    private var gearLeadingAfterBadge: NSLayoutConstraint!
    private var textLeadingDefault: [NSLayoutConstraint] = []
    private var textLeadingAfterBadge: [NSLayoutConstraint] = []
    private var textLeadingAfterGear: [NSLayoutConstraint] = []
    private var copiedGeneration = 0
    private let siteControlsButton = SiteControlsButton()
    public let translationButton = URLFieldButton(role: .translation)
    private var translationWidth: NSLayoutConstraint!
    private var translationSpacing: NSLayoutConstraint!
    private var pageTranslationAction: (String, () -> Void)?
    private var translationActions: [(String, () -> Void)] = []
    public private(set) var translationMenu: NSMenu?

    public func showTranslation(_ actions: [(String, () -> Void)], status: String?, offer: Bool = true) {
        pageTranslationAction = actions.first
        let actions = offer ? actions : []
        if translationActions.isEmpty && actions.isEmpty && translationButton.isHidden { return }
        translationActions = actions
        translationButton.setAccessibilityValue(status)
        translationButton.toolTip = status ?? "Translate Page"
        guard translationButton.isHidden != (actions.isEmpty || copyLinkButton.isHidden) else { return }
        updateTranslationButton()
        updateExtensionLayout()
    }

    private func updateTranslationButton() {
        let hidden = translationActions.isEmpty || copyLinkButton.isHidden
        translationButton.isHidden = hidden
        translationWidth.constant = hidden ? 0 : 24
        translationSpacing.constant = hidden ? 0 : -4
    }

    public var pageTranslationItem: NSMenuItem? {
        guard let (title, perform) = pageTranslationAction else { return nil }
        return SidebarMenuItem(title) { [weak self] in
            guard let self, pageTranslationAction?.0 == title else { return }
            perform()
        }
    }

    @objc private func openTranslationMenu() {
        guard !translationButton.isHidden else { return }
        let menu = itemMenu(translationActions.map { SidebarMenuItem($0.0, perform: $0.1) })
        translationMenu = menu
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: translationButton.bounds.maxY), in: translationButton)
        translationMenu = nil
    }

    private let passwordOfferButton = URLFieldButton(role: .passwordOffer)
    private var passwordOfferWidth: NSLayoutConstraint!
    private var passwordOfferSpacing: NSLayoutConstraint!
    private var passwordOfferTitle: String?
    public var onPasswordOffer: (() -> Void)?
    public var checkPasswordOfferButton: NSButton { passwordOfferButton }

    public func showPasswordOffer(_ title: String?) {
        guard passwordOfferTitle != title else { return }
        passwordOfferTitle = title
        updatePasswordOffer()
        updateExtensionLayout()
    }

    private func updatePasswordOffer() {
        let title = copyLinkButton.isHidden ? nil : passwordOfferTitle
        passwordOfferButton.showPasswordOffer(title)
        passwordOfferWidth.constant = title == nil ? 0 : 24
        passwordOfferSpacing.constant = title == nil ? 0 : -4
    }
    private let inFieldActions = ExtensionActionsStrip()
    public let actionsRow = ExtensionActionsRow()
    private var hostTrailingToActions: [NSLayoutConstraint] = []
    private var inFieldActionsWidth: NSLayoutConstraint?
    private var hostTrailingToCopy: [NSLayoutConstraint] = []
    private var hostTrailingToEdge: [NSLayoutConstraint] = []
    public var siteControlsBlocked = false {
        didSet {
            siteControlsButton.showsBlockedDot = siteControlsBlocked
            siteControlsButton.setAccessibilityValue(siteControlsBlocked ? "Permission blocked" : "")
        }
    }
    public var extensionActions: [ExtensionActionItem] = [] {
        didSet { updateExtensionActions() }
    }
    public var onSiteControls: ((NSRect) -> Void)?
    public var onExtensionAction: ((ExtensionActionItem) -> Void)?
    public var onExtensionMenu: ((ExtensionActionItem) -> NSMenu?)?
    public var onExtensionAnchor: ((NSRect) -> Void)?
    private var actionsHeight: NSLayoutConstraint!
    private var favorites = NSStackView()
    private var favoriteColumns = 0
    private var favoritesHeight: NSLayoutConstraint!
    private let listScroll = SidebarScrollView()
    private let rows = SidebarRowList()
    private var rowLayout = SidebarListLayout()
    private var renderedRange: Range<Int>?
    private var updatingRowRange = false
    private let aboveRows = NSView()
    private let belowRows = NSView()
    private lazy var aboveRowsHeight = aboveRows.heightAnchor.constraint(equalToConstant: 0)
    private lazy var belowRowsHeight = belowRows.heightAnchor.constraint(equalToConstant: 0)
    private var offscreenRows: [String: SidebarOffscreenRow] = [:]
    private let pinnedHeading = NSAccessibilityElement()
    private let todayHeading = NSAccessibilityElement()
    private var hintSpaceID: String?
    private var pendingPinHint: (id: String, staleSelection: String?)?
    var renameHintClock: () -> CFTimeInterval = CACurrentMediaTime
    private var rowViews: [String: SidebarRowView] = [:]
    private var splitOwners: [String: String] = [:]
    private var noTabsRows: [String: SidebarNoTabsRow] = [:]
    private var retiringRows: [String: SidebarRowView] = [:]
    private var fadeFrame: (id: String, frame: NSRect)?
    private var favoriteTiles: [String: FavoriteTile] = [:]
    private weak var organizeCheckSource: SidebarRowView?
    private var organizeCheckPoint = CGPoint.zero
    private lazy var todayDivider = SidebarTodayDivider(frame: .zero)
    private lazy var newTabRow: SidebarNewTabRow = {
        let row = SidebarNewTabRow(frame: .zero)
        row.onPress = { [weak self] in self?.onNewTab?() }
        return row
    }()
    private let dock = SpaceDockView()
    public let mediaCard = SidebarMediaCard()
    private let bottomBar = NSView()
    private let spaceViewport = NSView()
    private let spaceColumn = NSStackView()
    private var spaceScroll = SpaceScrollState()
    // Store replies reset gesture state; the wheel pause must survive those resets.
    private var wheelPausedUntil = -Double.infinity
    private let pullIndicator = SpacePullIndicator(frame: .zero)
    private var pullTimer: Timer?
    var pullClock: () -> CFTimeInterval = CACurrentMediaTime
    private var pullStep: (() -> Void)?
    private var wheelPullPlaying = false
    // U25b: the app’s per-window row state — the row switch from the core’s settings record
    // and the live strip’s crashed and unread tabs. The section’s chevron rides in the space
    // snapshot (pinned_collapsed), so every window shows the same one.
    public var newTabRowShown = true {
        didSet {
            guard oldValue != newTabRowShown else { return }
            reconcileRows(pinned: snapshotSpace?.pinned ?? [], today: snapshotSpace?.today ?? [])
            scheduleScrollPrebuild()
        }
    }
    /// U27d: the Appearance pane's Tooltips switch, applied to this sidebar's tooltip. Off, row
    /// tooltips and button tooltips stay silent; the rows' accessibility help is unchanged.
    public var tooltipsShown = true { didSet { tooltip.isEnabled = tooltipsShown } }
    // The Spaces pane's Natural / Reversed choice (U27c): one setting for every window, read
    // from the workspace's settings record and handed to the paging pipeline.
    public var spaceScrollDirection: SpaceScrollDirection = .natural
    public struct RowPresentation {
        public var rowStates: [String: EngineAdapter.RowState] = [:]
        public var favicons: [String: NSImage] = [:]
        public var crashedItems: Set<String> = []
        public var unreadItems: Set<String> = []
    }

    public private(set) var rowPresentation = RowPresentation()
    private var paintedRowPresentation = RowPresentation()

    public func stageRowPresentation(rowStates: [String: EngineAdapter.RowState], crashedItems: Set<String>, unreadItems: Set<String>) {
        rowPresentation.rowStates = rowStates
        rowPresentation.crashedItems = crashedItems
        rowPresentation.unreadItems = unreadItems
    }
    public var onFaviconRowsChanged: (() -> Void)?

    public func faviconRows(in spaceID: String) -> [Row] {
        guard snapshotSpace?.id == spaceID else { return [] }
        let list = rows.arrangedSubviews.compactMap { ($0 as? SidebarRowView)?.row }
        return favoriteTiles.values.map(\.row) + list.flatMap { row in
            row.kind == .split ? paneRows(of: row.id) : [row]
        }
    }
    public var onMute: ((String, Bool) -> Void)?
    public var onNewTab: (() -> Void)?
    public var onClearToday: (() -> Void)?
    // U26f: a private window is one space with Today only: no pins, favourites, folders, dock
    // or space menu, a "Private" badge by the URL field, and Close instead of Archive.
    public var privateWindow = false { didSet { applyPrivateMode() } }
    private enum ScrollOrigin { case page, rail, list }
    private enum ScrollAxis { case horizontal, vertical }
    private var scrollOrigin: ScrollOrigin?
    private var scrollAxis: ScrollAxis?
    private weak var gestureScroll: NSScrollView?
    private var scrollPreviews: [SidebarView] = []
    private var preparedScrollPreviews: [String: SidebarView] = [:]
    private var scrollPrebuildScheduled = false
    private var deferredScrollSnapshots: [(SidebarView) -> Void] = []
    private var scrollSnapshotDrainScheduled = false
    private var showingScrollPages = false
    private var scrollGestureActive = false
    private var lastScrollEventAt: CFTimeInterval = 0
    private var gestureExpiryTimer: Timer?
    private var momentumQuietDeadline: CFTimeInterval = 0
    private var momentumQuietTimer: Timer?
    public var onAutoArchiveReady: (() -> Void)?
    public var canPublishAutoArchive: Bool {
        let gestureActive = (scrollGestureActive || momentumQuietTimer != nil) && pullClock() - lastScrollEventAt < 2
        return renamingID == nil && spaceRenameField == nil && !tooltip.menuTracking && drag == nil && !dragSettling && !gestureActive && !showingScrollPages && !wheelPullPlaying && !listScroll.isRevealing
    }
    private func notifyAutoArchiveReady() {
        scheduleScrollPrebuild()
        if canPublishAutoArchive { onAutoArchiveReady?() }
    }
    func stepGestureExpiry() {
        guard gestureExpiryTimer != nil, pullClock() - lastScrollEventAt >= 2 else { return }
        gestureExpiryTimer?.invalidate()
        gestureExpiryTimer = nil
        scrollGestureActive = false
        notifyAutoArchiveReady()
    }
    // Momentum can follow an ended gesture with no flag from AppKit; a publish at the gesture end
    // moves rows while momentum is still scrolling.
    private func armMomentumQuiet() {
        momentumQuietTimer?.invalidate()
        momentumQuietDeadline = pullClock() + SidebarMetrics.momentumQuiet
        let timer = Timer(timeInterval: SidebarMetrics.momentumQuiet, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.stepMomentumQuiet() }
        }
        RunLoop.main.add(timer, forMode: .common)
        momentumQuietTimer = timer
    }
    func stepMomentumQuiet() {
        guard momentumQuietTimer != nil, pullClock() >= momentumQuietDeadline else { return }
        cancelMomentumQuiet()
        notifyAutoArchiveReady()
    }
    private func cancelMomentumQuiet() {
        momentumQuietDeadline = 0
        momentumQuietTimer?.invalidate()
        momentumQuietTimer = nil
    }
    private var scrollGeneration = 0
    private let isScrollPreview: Bool
    private let favoriteIconText: (String) -> String?
    private var laidOutSidebarWidth: CGFloat = 0
    private var spacePagePitch: Double { Double(bounds.width) }

    public convenience init(snapshot: WorkspaceSnapshot, favoriteIconText: @escaping (String) -> String? = { _ in nil }) {
        self.init(snapshot: snapshot, favoriteIconText: favoriteIconText, previewIndex: nil)
    }

    private init(snapshot: WorkspaceSnapshot, favoriteIconText: @escaping (String) -> String?, previewIndex: Int?) {
        self.snapshot = snapshot
        self.favoriteIconText = favoriteIconText
        self.isScrollPreview = previewIndex != nil
        if previewIndex == nil, CommandLine.arguments.contains("--ararat-screen=space-wheel-motion") {
            wheelDrawnRow = SpaceWheelDrawnRow()
        }
        self.selectedID = Self.sidebarSelection(snapshot)
        self.spaceIndex = previewIndex ?? snapshot.spaces.firstIndex { $0.id == snapshot.shownSpaceId } ?? 0
        super.init(frame: .zero)
        build()
        reload()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    @objc public func showCreateSpace(_ sender: Any? = nil) { setCreateSpaceOpen(true) }

    // MARK: P4 check seams

    /// The create-space page's state, for the app's `create-space` check (the harness drives
    /// its own button; this reads the same view the owner used).
    public var checkCreateSpace: (open: Bool, submitting: Bool, buttonEnabled: Bool, name: String, error: String, errorShown: Bool) {
        creation.checkState
    }

    public func checkTypeSpaceName(_ text: String) { creation.checkType(text) }

    /// A Return: false when the page was already submitting, so a check can prove one press
    /// makes one request.
    @discardableResult
    public func checkSubmitSpaceName() -> Bool { creation.checkSubmit() }

    /// The window-drag check's points in the sidebar's empty areas (P4): the space below the
    /// last row while the rows do not fill the list, the bottom bar outside the dock's cells,
    /// and the column's gap above the bottom bar. Window coordinates.
    public func checkDragAreaPoints() -> [String: NSPoint] {
        layoutSubtreeIfNeeded()
        listScroll.layoutSubtreeIfNeeded()
        var points: [String: NSPoint] = [:]
        let clipHeight = listScroll.contentView.bounds.height
        if listScroll.contentView.bounds.minY <= 0.5, rows.frame.height + 8 < clipHeight {
            let list = listScroll.convert(listScroll.bounds, to: nil)
            points["below_rows"] = NSPoint(x: list.midX,
                                           y: list.minY + (clipHeight - rows.frame.height) / 2)
        }
        if dock.bounds.width > 0 {
            let rightmost = dock.subviews.map { $0.frame.maxX }.max() ?? 0
            if rightmost + 4 < dock.bounds.width {
                points["dock_gap"] = dock.convert(NSPoint(x: rightmost + 4, y: dock.bounds.midY), to: nil)
            }
        }
        points["column_gap"] = bottomBar.convert(NSPoint(x: bottomBar.bounds.midX, y: bottomBar.bounds.maxY + 5), to: nil)
        return points
    }

    /// The window-drag check's points on a row and on the open space's dock cell: presses there
    /// must not move the window.
    public func checkRowPoint() -> NSPoint? {
        layoutSubtreeIfNeeded()
        guard let id = selectedRowID ?? rowViews.keys.sorted().first, let row = rowViews[id] else { return nil }
        return row.convert(NSPoint(x: row.bounds.midX, y: row.bounds.midY), to: nil)
    }

    public func checkDockCellPoint() -> NSPoint? {
        layoutSubtreeIfNeeded()
        guard let cell = dock.subviews.first(where: { ($0 as? SpaceDockButton)?.spaceID == snapshotSpace?.id })
                ?? dock.subviews.first else { return nil }
        return cell.convert(NSPoint(x: cell.bounds.midX, y: cell.bounds.midY), to: nil)
    }

    public func checkDockShowsSpace(_ id: String) -> Bool {
        dock.subviews.contains { ($0 as? SpaceDockButton)?.spaceID == id }
    }

    public func clickSpaceForPerformanceCheck(_ id: String) -> Bool {
        guard let button = dock.subviews.compactMap({ $0 as? SpaceDockButton }).first(where: { $0.spaceID == id }),
              let window else { return false }
        let point = button.convert(NSPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil)
        for type: NSEvent.EventType in [.leftMouseDown, .leftMouseUp] {
            guard let event = NSEvent.mouseEvent(with: type, location: point, modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseDown ? 1 : 0) else { return false }
            if type == .leftMouseDown { button.mouseDown(with: event) }
            else { button.mouseUp(with: event) }
        }
        return true
    }

    /// The row list's scroller with the polish rule applied (P4 item 5): the style and whether
    /// the overlay knob is currently allowed to show.
    public var checkListScroller: (style: NSScroller.Style, hasVerticalScroller: Bool) {
        (listScroll.scrollerStyle, listScroll.hasVerticalScroller)
    }

    /// A wheel through the same path a device takes; the check's scroll needs the list to react
    /// (hairlines, knob) without a real event loop.
    public func checkScrollList(dx: CGFloat, dy: CGFloat) {
        guard let cg = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2,
                               wheel1: Int32(dy), wheel2: Int32(dx), wheel3: 0),
              let event = NSEvent(cgEvent: cg) else { return }
        listScroll.scrollWheel(with: event)
    }

    public func setCreateSpaceOpen(_ open: Bool, scrolling: Bool = false) {
        guard open != createSpaceOpen else { return }
        if open && libraryOpen { setLibraryOpen(false, scrolling: scrolling) }
        finishRowMotion()
        if !scrolling { clearScrollPresentation(); spaceScroll = SpaceScrollState() }
        if open { creationLookSpaceID = snapshotSpace?.id }
        createSpaceOpen = open
        if !open { tabForNewSpace = nil }
        if open { downloadsPopover?.close() }
        libraryButton.isHidden = open
        dock.isHidden = open || privateWindow
        plusButton.isHidden = open
        updateDockSelection()
        if open && creation.superview == nil { addSubview(creation, positioned: .below, relativeTo: libraryButton); creation.frame = bounds }
        if !open && !scrolling { creation.removeFromSuperview() }
        creation.isHidden = !open
        creation.active = open
        mainColumn.isHidden = open || libraryOpen || noSpaceArchive != nil
        if open {
            renameGeneration += 1
            creation.begin(profileName: snapshot.profileDisplayName(snapshotSpace?.profileName ?? "Default"))
            if snapshot.spaces.isEmpty {
                creation.choose(from: snapshot.profiles, preferred: snapshot.suggestedProfile)
            }
            let wasKey = window?.isKeyWindow == true
            deferredFocus.request(from: self) { [weak self] window in
                guard let self, self.createSpaceOpen,
                      wasKey || WorkspaceCommands.allowsPageCommand(window.firstResponder) else { return }
                self.creation.focusName()
            }
        }
        refreshLook()
        onCreatePageChanged?()
    }

    public func applyCreatedSpace(snapshot: WorkspaceSnapshot) {
        if deferScrollSnapshot({ $0.applyCreatedSpace(snapshot: snapshot) }) { return }
        let tab = tabForNewSpace
        creation.finish(error: nil)
        applySelection(snapshot: snapshot)
        if let index = snapshot.spaces.firstIndex(where: { $0.id == snapshot.shownSpaceId }) { showSpace(at: index) }
        setCreateSpaceOpen(false)
        if let tab, let space = snapshot.spaces.first(where: { $0.id == snapshot.shownSpaceId }),
           snapshot.spaces.contains(where: { source in source.id != space.id && source.today.contains { $0.id == tab && $0.parentId == source.todayId } }) {
            menuMove(tab, container: space.todayId, index: Int(space.todayCount))
        }
    }

    public func creationFailed(_ message: String) { creation.finish(error: message) }

    @objc private func showNewSpaceMenu(_ sender: NSButton) {
        tooltip.dismiss()
        newSpaceMenu.popUp(positioning: nil, at: NSPoint(x: 0, y: sender.bounds.maxY), in: sender)
    }

    @objc public func toggleLibrary(_ sender: Any? = nil) { if !privateWindow { setLibraryOpen(!libraryOpen) } }

    public var canShowDownloads: Bool { !privateWindow || downloadsModel?.hasSessionDownloads == true }

    public func showDownloads() {
        if privateWindow { downloadsPopover?.show() }
        else { setLibraryOpen(true, downloads: true) }
    }

    public func setDownloadsModel(_ model: DownloadsModel) {
        downloadsModel = model
        library.setDownloadsModel(model)
        let popover = DownloadsPopover(model: model, anchor: libraryButton)
        popover.showsLibrary = !privateWindow
        popover.openLibrary = { [weak self] in self?.setLibraryOpen(true, downloads: true) }
        // The Library bubble would sit over the popover, and its idle timer would re-show it.
        popover.onShow = { [weak self] in
            self?.tooltip.dismiss()
            self?.refreshDownloadMark()
        }
        library.onShowDownloads = { [weak self] in self?.refreshDownloadMark() }
        downloadsPopover = popover
        libraryButton.onHover = { [weak self] in self?.downloadsPopover?.show() }
        model.onChange = { [weak self, weak model] in
            guard let self, let model else { return }
            self.libraryButton.progress = model.progress
            self.library.refreshDownloads()
            if !model.hasSessionDownloads { self.downloadsPopover?.close() }
            else if self.downloadsPopover?.isShown == true { self.downloadsPopover?.show() }
            self.refreshDownloadMark()
        }
        libraryButton.progress = model.progress
        refreshDownloadMark()
    }

    private func refreshDownloadMark() {
        if downloadsPopover?.isOpen == true || (libraryOpen && library.page == .downloads) {
            downloadsModel?.markResultsSeen()
        }
        libraryButton.resultMark = downloadsModel?.resultMark
    }

    @objc private func libraryButtonClicked(_ sender: Any?) {
        if downloadsModel?.hasSessionDownloads == true { downloadsPopover?.show() }
        else if !privateWindow { toggleLibrary(sender) }
    }

    public func flyDownload(from source: NSView, name: String) {
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion,
              let window, source.window === window, let root = window.contentView else { return }
        let origin = root.convert(NSPoint(x: source.bounds.midX, y: source.bounds.midY), from: source)
        let destination = root.convert(NSPoint(x: libraryButton.bounds.midX, y: libraryButton.bounds.midY), from: libraryButton)
        let icon = NSImageView(frame: NSRect(x: origin.x - 12, y: origin.y - 12, width: 24, height: 24))
        icon.image = downloadIcon(name)
        icon.identifier = NSUserInterfaceItemIdentifier("download-flight")
        icon.setAccessibilityHidden(true)
        icon.wantsLayer = true
        root.addSubview(icon, positioned: .above, relativeTo: nil)
        icon.layer?.anchorPoint = CGPoint(x: 0.5, y: 0.5)
        icon.layer?.position = destination
        let path = CGMutablePath()
        path.move(to: origin)
        path.addQuadCurve(to: destination, control: CGPoint(x: (origin.x + destination.x) / 2, y: max(origin.y, destination.y) + 80))
        let flight = CAKeyframeAnimation(keyPath: "position")
        flight.path = path; flight.duration = 1.10
        flight.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        CATransaction.begin()
        CATransaction.setCompletionBlock { icon.removeFromSuperview() }
        icon.layer?.add(flight, forKey: "flight")
        CATransaction.commit()
    }

    private var downloadsCheckEnabled: Bool {
        CommandLine.arguments.contains("--ararat-check=downloads") || CommandLine.arguments.contains("--ararat-screen=downloads")
    }
    public func downloadsCheckState() -> [String: Any] {
        guard downloadsCheckEnabled else { return [:] }
        let progress: String
        switch libraryButton.progress {
        case .none: progress = "none"
        case .indeterminate: progress = "indeterminate"
        case .fraction: progress = "fraction"
        case .paused: progress = "paused"
        }
        let flight = window?.contentView?.subviews.contains { $0.identifier?.rawValue == "download-flight" } ?? false
        let ring = libraryButton.ring
        let dot = libraryButton.resultDot
        let ringVisible = !ring.isHidden && ring.superlayer != nil && ring.bounds.width > 0 && ring.bounds.height > 0 && ring.opacity > 0 && ring.strokeEnd > 0 && ring.path != nil
        let panel = downloadsPopover?.checkWindow
        let buttonFrame = window.map { $0.convertToScreen(libraryButton.convert(libraryButton.bounds, to: nil)) } ?? .zero
        let panelFrame = panel?.frame ?? .zero
        let inside = window.map { $0.frame.insetBy(dx: -1, dy: -1).contains(panelFrame) } ?? false
        let fittingHeight = DownloadsPopover.headerHeight + CGFloat(downloadsPopover?.rows.count ?? 0) * DownloadsPopover.rowHeight
        let metrics = downloadsPopover?.checkMetrics ?? [:]
        return ["progress": progress, "ring_visible": ringVisible, "items": downloadsModel?.items.map { ["id": $0.id, "name": $0.name, "state": $0.state, "received": $0.received, "total": $0.total, "restored": $0.restored, "paused": $0.paused, "actions": $0.actions] as [String: Any] } ?? [],
                "result_dot": !dot.isHidden && dot.superlayer != nil && !dot.bounds.isEmpty,
                "list": downloadsPopover?.isOpen ?? false, "library_action": downloadsPopover?.library.title ?? "",
                "rows": downloadsPopover?.rows.mapValues { UInt(bitPattern: ObjectIdentifier($0)) } ?? [:],
                "popover_inside_above": panel != nil && inside && panelFrame.minY >= buttonFrame.maxY - 1,
                "popover_readable": panel != nil && panelFrame.width >= DownloadsPopover.contentWidth && panelFrame.height >= fittingHeight,
                "popover_metrics": metrics, "hover_fired": downloadsHoverFired,
                "page_actions_fit": library.downloadsPage.actionButtonsFit,
                "page_rows_layout": library.downloadsPage.rowsLeadingAndStatusFit,
                "library_open": libraryOpen, "library_page": library.page.rawValue,
                "page_ids": library.downloadsPage.entries.map(\.id), "flight": flight,
                "clear_title": library.downloadsPage.clear.title, "clear_enabled": library.downloadsPage.clear.isEnabled]
    }
    public func downloadsCheckSearch(_ query: String) {
        guard downloadsCheckEnabled else { return }
        library.downloadsPage.search.stringValue = query
        library.downloadsPage.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
    }
    public func downloadsCheckClearAll() {
        guard downloadsCheckEnabled else { return }
        if privateWindow { downloadsPopover?.clear.performClick(nil) }
        else { library.downloadsPage.clear.performClick(nil) }
    }
    public func downloadsCheckPageStatus(id: String) -> NSTextField? {
        let page = library.downloadsPage
        guard downloadsCheckEnabled, let index = page.entries.firstIndex(where: { $0.id == id }),
              let row = page.table.view(atColumn: 0, row: index, makeIfNecessary: false) as? DownloadRowView,
              row.itemID == id, !row.status.isHiddenOrHasHiddenAncestor, !row.status.visibleRect.isEmpty else { return nil }
        return row.status
    }
    public func downloadsCheckDragURL(id: String, page: Bool) -> String? {
        guard downloadsCheckEnabled else { return nil }
        let row: DownloadRowView?
        if page, let index = library.downloadsPage.entries.firstIndex(where: { $0.id == id }) {
            row = library.downloadsPage.table.view(atColumn: 0, row: index, makeIfNecessary: true) as? DownloadRowView
        } else { row = downloadsPopover?.rows[id] }
        return (row?.draggingItem()?.item as? NSPasteboardWriting)?.pasteboardPropertyList(forType: .fileURL) as? String
    }
    public func downloadsCheckHover() {
        guard downloadsCheckEnabled else { return }
        downloadsHoverFired = false
        libraryButton.checkHover { [weak self] in
            guard let self else { return }
            self.downloadsHoverFired = true
            FileHandle.standardError.write(Data("ararat-trace: downloads hover seam: popover shown=\(self.downloadsPopover?.isShown ?? false)\n".utf8))
        }
    }
    public func downloadsCheckClosePopover() { if downloadsCheckEnabled { downloadsPopover?.close() } }
    public func downloadsCheckOpenLibrary() { if downloadsCheckEnabled { downloadsPopover?.library.performClick(nil) } }
    public func downloadsCheckShowPage() { if downloadsCheckEnabled { library.downloadsButton.performClick(nil) } }
    public var downloadsCheckPopoverWindow: NSWindow? { downloadsCheckEnabled ? downloadsPopover?.checkWindow : nil }

    // U26f private-window check seams.
    public var checkPrivateBadgeVisible: Bool { !privateBadgeGlyph.isHidden && privateBadgeGlyph.superview != nil }
    /// D5: the badge is the board's mask glyph, 16 pt, template, described as "Private".
    public var checkPrivateBadgeGlyph: NSImageView { privateBadgeGlyph }
    public var checkPrivateSpaceRowVisible: Bool { !spaceNameRow.isHidden }
    public var checkPrivateSpaceName: String { spaceNameRow.checkName }
    public var checkPrivateSpaceNameFontSize: CGFloat { spaceNameRow.checkNameFontSize }
    public var checkPrivateDockHidden: Bool { dock.isHidden }
    public var checkPrivateFavoritesHidden: Bool { favorites.isHidden }
    public var checkPrivateLibraryOpen: Bool { libraryOpen }
    public var checkPrivateDownloadsLibraryRowHidden: Bool { downloadsPopover?.showsLibrary == false }
    public var checkDownloadIDs: [String] { downloadsModel?.items.map(\.id) ?? [] }
    public func checkPrivateCloseLabel(_ id: String) -> String? { rowViews[id]?.closeLabel }
    public var checkPrivateTodayRows: [String] { snapshotSpace?.today.map(\.id) ?? [] }
    public var checkPrivatePinnedRows: [String] { snapshotSpace?.pinned.map(\.id) ?? [] }
    public var checkPrivateFavoriteRows: [String] { snapshotSpace?.favorites.map(\.id) ?? [] }

    public func searchArchive(_ query: String) -> Int {
        library.setSearchQuery(query)
        return library.filteredEntries.count
    }

    private func updateLibrary() {
        library.update(archive: snapshot.archive, spaceless: privateWindow ? [] : snapshot.spacelessArchives)
        tooltip.capture(in: library)
    }

    private weak var archiveSync: WorkspaceSync?
    private var archiveWindow = ""

    public func setArchiveSync(_ sync: WorkspaceSync?, windowID: String) {
        archiveSync = sync
        archiveWindow = windowID
    }

    public func setLibraryOpen(_ open: Bool, scrolling: Bool = false, downloads: Bool = false) {
        // A private workspace has no Library archive page.
        if privateWindow && open { return }
        if open { if downloads { library.showDownloads() } else { library.showArchive() } }
        guard open != libraryOpen else { return }
        if open && createSpaceOpen { setCreateSpaceOpen(false, scrolling: scrolling) }
        finishRowMotion()
        if !scrolling { clearScrollPresentation(); spaceScroll = SpaceScrollState() }
        if open {
            renameGeneration += 1
            libraryLookSpaceID = snapshotSpace?.id
        }
        libraryOpen = open
        library.setOpen(open, sync: archiveSync, windowID: archiveWindow)
        refreshDownloadMark()
        libraryNeedsFocus = open
        if open && library.superview == nil { addSubview(library, positioned: .below, relativeTo: libraryButton) }
        if !open && !scrolling { library.removeFromSuperview() }
        library.isHidden = !open
        updateLibrary()
        mainColumn.isHidden = open || createSpaceOpen || noSpaceArchive != nil
        libraryButton.libraryOpen = open
        updateDockSelection()
        if open { window?.makeFirstResponder(self) }
        refreshLook()
        onLibraryChanged?(open, scrolling)
    }

    func libraryDidLand() {
        if libraryOpen && libraryNeedsFocus && !showingScrollPages {
            libraryNeedsFocus = false
            let generation = renameGeneration
            let wasKey = window?.isKeyWindow == true
            deferredFocus.request(from: self) { [weak self] window in
                guard let self, self.renameGeneration == generation, self.libraryOpen, !self.showingScrollPages,
                      wasKey || WorkspaceCommands.allowsPageCommand(window.firstResponder) else { return }
                self.library.focusSearch()
            }
        }
    }

    public func applyRestore(snapshot: WorkspaceSnapshot) {
        if deferScrollSnapshot({ $0.applyRestore(snapshot: snapshot) }) { return }
        applySelection(snapshot: snapshot)
        if let index = snapshot.spaces.firstIndex(where: { $0.id == snapshot.shownSpaceId }) { showSpace(at: index) }
        setLibraryOpen(false)
    }

    override public var acceptsFirstResponder: Bool { true }
    override public func cancelOperation(_ sender: Any?) {
        if drag != nil { cancelDrag(); return }
        if createSpaceOpen { if !creation.submitting { setCreateSpaceOpen(false) } }
        else if libraryOpen { setLibraryOpen(false) } else { _ = nextResponder?.tryToPerform(#selector(NSResponder.cancelOperation(_:)), with: sender) }
    }

    public var spaceShown: Int { spaceIndex }
    public var selectedRowID: String? { selectedID }

    public func organizeCheckBegin(id: String, destination: String, exposeDockDot: Bool = false) -> Bool {
        layoutSubtreeIfNeeded()
        guard let window, let source = rowViews[id], let geometry = dragGeometry(),
              let origin = geometry.rows.first(where: { $0.row.id == id })?.frame else { return false }
        var start = CGPoint(x: origin.midX, y: origin.midY)
        let target: CGPoint
        if destination == "favorites" { target = CGPoint(x: geometry.favorites.midX, y: geometry.favorites.midY) }
        else if destination == "today" { target = CGPoint(x: geometry.list.midX, y: geometry.list.maxY - 2) }
        else if destination == "dock" || destination.hasPrefix("dock:") {
            let id = destination == "dock" ? "organize-other" : String(destination.dropFirst(5))
            guard let cell = geometry.dock.first(where: { $0.space.id == id }) else { return false }
            if exposeDockDot { start.y = origin.maxY - 6 }
            target = CGPoint(x: cell.frame.midX, y: exposeDockDot ? cell.frame.minY + 3 : cell.frame.midY)
        } else {
            guard let entry = geometry.rows.first(where: { $0.row.id == destination }) else { return false }
            target = destination == "organize-inner" ? CGPoint(x: entry.frame.midX, y: entry.frame.midY) : CGPoint(x: entry.frame.midX, y: entry.frame.minY + 0.5)
        }
        func event(_ type: NSEvent.EventType, _ point: CGPoint) -> NSEvent? {
            let native = convert(CGPoint(x: point.x, y: bounds.height - point.y), to: nil)
            return NSEvent.mouseEvent(with: type, location: native, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
        }
        guard let down = event(.leftMouseDown, start), let moved = event(.leftMouseDragged, CGPoint(x: start.x + 4, y: start.y)), let over = event(.leftMouseDragged, target) else { return false }
        organizeCheckSource = source
        organizeCheckPoint = target
        source.mouseDown(with: down)
        source.mouseDragged(with: moved)
        source.mouseDragged(with: over)
        return true
    }

    public var dockCheckView: SpaceDockView { dock }

    public func dockCheckDrag(over id: String) -> (point: CGPoint, frame: CGRect, state: SpaceDockView.CellState, refused: Bool, alpha: CGFloat)? {
        guard let drag, drag.active,
              let cell = dock.subviews.compactMap({ $0 as? SpaceDockButton }).first(where: { $0.spaceID == id }) else { return nil }
        return (drag.position, dragRect(cell), cell.glyph, cell.refused, cell.alphaValue)
    }

    public var dockCheckFavoritePages: [String: Set<String>] {
        var pages: [String: Set<String>] = [:]
        for page in [self] + scrollPreviews {
            if let id = page.snapshotSpace?.id { pages[id] = Set(page.favoriteTiles.keys) }
        }
        return pages
    }

    public func dockCheckEnableDragAnimation() {
        guard CommandLine.arguments.contains(where: { $0 == "--ararat-check=dock" || $0 == "--ararat-screen=dock" }) else { return }
        dragReduceMotion = { false }
    }
    public var organizeCheckSettleDuration: CFTimeInterval? { dragCopyView?.layer?.animation(forKey: "drag.settle")?.duration }
    public var dragCheckPoint: CGPoint { organizeCheckPoint }
    public var organizeCheckDragging: Bool { drag?.active == true }
    public var organizeCheckIdle: Bool { drag == nil && !dragSettling }
    public var organizeCheckDropLine: Bool { dropIndicator.superlayer != nil }
    public func organizeCheckHint(id: String) -> Bool { rowViews[id]?.hintTimer != nil }
    public func organizeCheckFolderOpen(id: String) -> Bool { rowViews[id]?.row.collapsed == false }

    public func organizeCheckAim(at point: CGPoint) {
        organizeCheckPoint = point
        moveDrag(to: point)
    }

    public func organizeCheckEnd(cancel: Bool = false) -> Bool {
        guard let source = organizeCheckSource, let window else { return false }
        if cancel {
            guard let key = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53) else { return false }
            interpretKeyEvents([key])
            return true
        }
        let native = convert(CGPoint(x: organizeCheckPoint.x, y: bounds.height - organizeCheckPoint.y), to: nil)
        guard let up = NSEvent.mouseEvent(with: .leftMouseUp, location: native, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { return false }
        source.mouseUp(with: up)
        organizeCheckSource = nil
        return true
    }

    private static let privateLook = Look(colors: [LookColor(red: 0.11, green: 0.11, blue: 0.12, x: 0.5, y: 0.5)],
                                         opacity: 1, grain: 0, glass: false, appearance: .dark)

    private static func sidebarSelection(_ snapshot: WorkspaceSnapshot) -> String? {
        guard let selected = snapshot.selectedId else { return nil }
        let rows = snapshot.spaces.flatMap { $0.today + $0.pinned + $0.favorites }
        var current = rows.first { $0.id == selected }
        var result = selected
        for _ in rows.indices {
            guard let row = current, let parent = rows.first(where: { $0.id == row.parentId }) else { break }
            if parent.kind == .split { result = parent.id }
            current = parent
        }
        return result
    }

    public func update(snapshot: WorkspaceSnapshot) {
        let work = SpaceWheelWork()
        defer { work?.end("snapshot-update") }
        traceSpaceWheelMotion("snapshot-update")
        if deferScrollSnapshot({ $0.update(snapshot: snapshot) }) { return }
        defer { requestedCloses.removeAll() }
        if !requestedCloses.isEmpty, self.snapshot.shownSpaceId == snapshot.shownSpaceId,
           let current = snapshotSpace, snapshot.spaces.contains(where: { $0.id == current.id }) {
            let remaining = Set(snapshot.spaces.flatMap { $0.today + $0.pinned + $0.favorites }.map(\.id))
            let removed = (current.today + current.pinned + current.favorites).filter { !remaining.contains($0.id) }
            let removedIDs = Set(removed.map(\.id))
            let roots = removed.filter { !removedIDs.contains($0.parentId) }
            if roots.count == 1, !requestedCloses.isDisjoint(with: removedIDs) {
                applyClose(id: roots[0].id, snapshot: snapshot)
                return
            }
        }
        let previous = self.snapshot.shownSpaceId
        let follows = previous != snapshot.shownSpaceId && snapshotSpace?.id == previous
        replaceSnapshot(snapshot, finishMotion: true)
        if follows, let id = snapshot.shownSpaceId { showSpaceWithoutNotification(id: id) }
    }

    private func applyPrivateMode() {
        guard privateWindow, privateBadgeGlyph.superview != nil else { return }
        dock.isHidden = true
        favorites.isHidden = true
        // D5: the mask sits in the field; "Private" is the space row in its normal place.
        privateBadgeGlyph.isHidden = false
        spaceNameRow.isHidden = false
        spaceNameRow.interactive = false
        downloadsPopover?.showsLibrary = false
        if libraryOpen { setLibraryOpen(false) }
        reload()
    }

    public func updateSelection(id: String?) {
        guard selectedID != id else { return }
        let previous = renderContext
        selectedID = id
        snapshot.selectedId = id
        renderSidebar(previous: previous)
        revealSelection()
        scheduleScrollPrebuild()
    }

    /// The look this sidebar is previewing while an editor drags, for the look check.
    public var lookPreviewForCheck: Look? { lookPreview?.look }
    public func previewLook(spaceID: String, look: Look?, active: Bool = true) {
        guard let index = snapshot.spaces.firstIndex(where: { $0.id == spaceID }) else { return }
        if active { lookPreview = (spaceID, look) }
        else if lookPreview?.spaceID == spaceID { lookPreview = nil }
        snapshot.spaces[index].look = look
        refreshLook()
        updateDockSelection(offset: pagePresentationOffset)
        scheduleScrollPrebuild()
    }

    private func keepingLookPreview(_ snapshot: WorkspaceSnapshot) -> WorkspaceSnapshot {
        guard let preview = lookPreview else { return snapshot }
        var snapshot = snapshot
        guard let index = snapshot.spaces.firstIndex(where: { $0.id == preview.spaceID }) else {
            lookPreview = nil
            return snapshot
        }
        snapshot.spaces[index].look = preview.look
        return snapshot
    }

    public func applySelection(snapshot: WorkspaceSnapshot) {
        traceSpaceWheelMotion("snapshot-selection")
        if deferScrollSnapshot({ $0.applySelection(snapshot: snapshot) }) { return }
        let selection = selectedID
        replaceSnapshot(snapshot)
        if selectedID != selection { revealSelection() }
    }

    private static func sameOutline(_ old: [Row], _ new: [Row]) -> Bool {
        old.elementsEqual(new) {
            $0.id == $1.id && $0.parentId == $1.parentId && $0.depth == $1.depth &&
                $0.kind == $1.kind && $0.collapsed == $1.collapsed
        }
    }

    private func replaceSnapshot(_ snapshot: WorkspaceSnapshot, finishMotion: Bool = false) {
        traceSpaceWheelMotion("snapshot-replace")
        if deferScrollSnapshot({ $0.replaceSnapshot(snapshot, finishMotion: finishMotion) }) { return }
        let snapshot = keepingLookPreview(snapshot)
        let previous = renderContext
        let oldSpace = self.snapshot.spaces.indices.contains(spaceIndex) ? self.snapshot.spaces[spaceIndex] : nil
        let nextIndex = snapshot.spaces.firstIndex { $0.id == oldSpace?.id }
            ?? (oldSpace == nil ? snapshot.spaces.firstIndex { $0.id == snapshot.shownSpaceId } : nil)
            ?? min(spaceIndex, max(0, snapshot.spaces.count - 1))
        let nextSpace = snapshot.spaces.indices.contains(nextIndex) ? snapshot.spaces[nextIndex] : nil
        let pinsChanged = !Self.sameOutline(oldSpace?.pinned ?? [], nextSpace?.pinned ?? [])
        let layoutChanged = oldSpace?.id != nextSpace?.id || pinsChanged ||
            !Self.sameOutline(oldSpace?.today ?? [], nextSpace?.today ?? []) ||
            !Self.sameOutline(oldSpace?.favorites ?? [], nextSpace?.favorites ?? [])
        if layoutChanged && finishMotion { finishRowMotion() }
        let anchors = layoutChanged ? visibleRowAnchors() : []
        if drag != nil, pinsChanged {
            drag?.sprungFolders.removeAll()
            drag?.folderHover.aim(at: nil, now: dragClock())
        }
        let spacesReordered = !previous.snapshot.spaces.elementsEqual(snapshot.spaces, by: { $0.id == $1.id })
        if layoutChanged || spacesReordered {
            listScroll.stopReveal()
            clearScrollPresentation()
            spaceScroll = SpaceScrollState()
        }
        self.snapshot = snapshot
        if spacesReordered {
            let surviving = Set(snapshot.spaces.map(\.id))
            spaceListOrigins = spaceListOrigins.filter { surviving.contains($0.key) }
        }
        spaceIndex = nextIndex
        if createSpaceOpen {
            if creation.directory != nil || snapshot.spaces.isEmpty {
                let chosen = creation.directory
                let available = snapshot.profiles.contains { $0.directory == chosen }
                creation.choose(from: snapshot.profiles, preferred: available ? chosen : snapshot.suggestedProfile)
                if chosen != nil, !available, !creation.submitting {
                    creation.finish(error: "Profile deleted. Check the new profile.")
                }
            } else {
                creation.prepare(profileName: snapshot.profileDisplayName(nextSpace?.profileName ?? "Default"))
            }
        }
        if previous.snapshot != snapshot { selectedID = Self.sidebarSelection(snapshot) }
        renderSidebar(previous: previous)
        if previous.snapshot != snapshot { scheduleScrollPrebuild() }
        if layoutChanged {
            layoutSubtreeIfNeeded()
            if let anchor = anchors.first(where: { rowLayout.rowIndices[$0.0] != nil }), let frame = listRowFrame(anchor.0) {
                listScroll.move(to: frame.minY - anchor.1)
            }
            refreshPointer()
        }
    }

    private func visibleRowAnchors() -> [(String, CGFloat)] {
        let viewport = listScroll.contentView.bounds
        guard viewport.minY > 0.5 else { return [] }
        return rowViews.keys.compactMap { id in listRowFrame(id).map { (id, $0) } }
            .filter { $0.1.intersects(viewport) && $0.0 != drag?.row.id }
            .sorted { $0.1.minY < $1.1.minY }
            .map { ($0.0, $0.1.minY - viewport.minY) }
    }

    public func applyClose(id: String, snapshot: WorkspaceSnapshot) {
        if deferScrollSnapshot({ $0.applyClose(id: id, snapshot: snapshot) }) { return }
        let selectionChanged = selectedID != Self.sidebarSelection(snapshot)
        clearScrollPresentation()
        layoutSubtreeIfNeeded()
        let oldFrames = rowViews.mapValues { presentedFrame($0) }
        if let last = snapshotSpace?.today.last,
           snapshotSpace?.today.contains(where: { $0.id == id }) == true,
           !(snapshot.spaces.first { $0.id == snapshotSpace?.id }?.today.contains { $0.id == last.id } ?? false),
           let frame = oldFrames[last.id] {
            fadeFrame = (last.id, frame)
        }
        for view in rowViews.values { view.layer?.removeAnimation(forKey: "row.close.move") }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        replaceSnapshot(snapshot)
        fadeFrame = nil
        layoutSubtreeIfNeeded()
        for (id, view) in rowViews {
            view.refreshHover()
            guard let old = oldFrames[id], let parent = view.superview else { continue }
            let offset = parent.convert(old, from: self).minY - view.frame.minY
            guard abs(offset) > 0.01 else { continue }
            let animation = CABasicAnimation(keyPath: "transform.translation.y")
            animation.fromValue = offset
            animation.toValue = 0
            animation.duration = SidebarMetrics.rowCloseMoveDuration
            animation.timingFunction = SidebarMetrics.easeOutCubic
            view.layer?.add(animation, forKey: "row.close.move")
        }
        CATransaction.commit()
        if selectionChanged { revealSelection() }
    }

    private func presentedFrame(_ view: NSView) -> NSRect {
        let frame = view.layer?.animation(forKey: "row.close.move") == nil
            ? view.frame : (view.layer?.presentation()?.frame ?? view.frame)
        return convert(frame, from: view.superview)
    }

    private func finishRowMotion() {
        for view in rowViews.values { view.layer?.removeAnimation(forKey: "row.close.move") }
        for id in Array(retiringRows.keys) { removeRow(id: id) }
    }

    private var snapshotSpace: SpaceSnapshot? {
        guard snapshot.spaces.indices.contains(spaceIndex) else { return nil }
        var space = snapshot.spaces[spaceIndex]
        if let drag, !drag.sprungFolders.isEmpty {
            space.pinned = sidebarPreviewPinned(space.pinned, sprungFolders: drag.sprungFolders)
        }
        return space
    }

    public func selectRow(id: String) -> Bool {
        let trace = CommandLine.arguments.contains("--ararat-check=private-window") || CommandLine.arguments.contains("--ararat-screen=private-window")
        guard snapshot.spaces.indices.contains(spaceIndex) else {
            if trace { FileHandle.standardError.write(Data("ararat-trace: private-sidebar select item=\(id) missing-space\n".utf8)) }
            return false
        }
        let space = snapshot.spaces[spaceIndex]
        guard let row = (space.favorites + space.pinned + space.today).first(where: { $0.id == id }) else {
            if trace { FileHandle.standardError.write(Data("ararat-trace: private-sidebar select item=\(id) missing-row selected=\(snapshot.selectedId ?? "nil") window=\(window?.windowNumber ?? -1)\n".utf8)) }
            return false
        }
        if trace { FileHandle.standardError.write(Data("ararat-trace: private-sidebar select item=\(id) found selected=\(snapshot.selectedId ?? "nil") window=\(window?.windowNumber ?? -1)\n".utf8)) }
        select(row)
        return true
    }

    // The ⌘W command carries no row: the adapter applies the R1/D2 rule to the core’s
    // current selection, so presses queued in one run-loop turn act in order.
    @objc public func closeSelectedTab(_ sender: Any?) {
        guard pageCommandsAllowed, let id = selectedID,
              snapshot.spaces.contains(where: { ($0.favorites + $0.pinned + $0.today).contains { $0.id == id && ($0.kind == .tab || $0.kind == .split) } }) else { return }
        onCloseSelected?()
    }

    public var pageCommandsAllowed: Bool {
        !createSpaceOpen && renamingID == nil && WorkspaceCommands.allowsPageCommand(window?.firstResponder)
    }

    public var canPinSelectedTab: Bool {
        guard pageCommandsAllowed, let space = snapshotSpace, let id = selectedID else { return false }
        return (space.today + space.pinned).contains { $0.id == id && $0.kind == .tab }
    }

    @objc public func pinSelectedTab(_ sender: Any?) {
        guard let onMove else { return }
        pinSelectedTab(using: onMove)
    }

    public func pinSelectedTab(using move: (String, String, Int, Bool, @escaping (WorkspaceSnapshot?) -> Void) -> Void) {
        guard canPinSelectedTab, let space = snapshotSpace, let id = selectedID else { return }
        let pinning = space.today.contains { $0.id == id }
        move(id, pinning ? space.pinnedId : space.todayId, 0, false) { [weak self] snapshot in
            guard let self, let snapshot else { return }
            self.replaceSnapshot(snapshot)
            if pinning { self.showPinHint(id: id, space: space.id) }
        }
    }

    public var selectedTabIsPinned: Bool {
        snapshotSpace?.pinned.contains { $0.id == selectedID && $0.kind == .tab } == true
    }

    public func showSpace(at index: Int) {
        showSpace(at: index, animatedReveal: true)
    }

    public func showAdjacentSpace(backwards: Bool) {
        let index = spaceIndex + (backwards ? -1 : 1)
        guard snapshot.spaces.indices.contains(index) else { return }
        showSpace(at: index)
    }

    public func restoreShownSpace() {
        guard let index = snapshot.spaces.firstIndex(where: { $0.id == snapshot.shownSpaceId }) else { return }
        showSpace(at: index, animatedReveal: false, notify: false)
    }

    public func showSpaceWithoutNotification(id: String) {
        if snapshotSpace?.id == id, !showingScrollPages || scrollPageIndex == spaceIndex {
            if showingScrollPages { traceSpaceWheelMotion("space-reply-matched") }
            else { revealSelection(animated: false) }
            return
        }
        showSpace(id: id, animatedReveal: false, notify: false)
    }

    private func showSpace(at index: Int, animatedReveal: Bool, notify: Bool = true) {
        guard snapshot.spaces.indices.contains(index) else { return }
        showSpace(id: snapshot.spaces[index].id, animatedReveal: animatedReveal, notify: notify)
    }

    private func showSpace(id spaceID: String, animatedReveal: Bool, notify: Bool) {
        if drag != nil { cancelDrag() }
        if snapshotSpace?.id != spaceID { spaceRenameField?.finish(commit: true) }
        listScroll.stopReveal()
        if !isScrollPreview, let id = snapshotSpace?.id { spaceListOrigins[id] = listScroll.contentView.bounds.minY }
        finishRowMotion()
        clearScrollPresentation()
        guard let index = snapshot.spaces.firstIndex(where: { $0.id == spaceID }) else { return }
        spaceScroll = SpaceScrollState()
        spaceIndex = index
        reload()
        layoutSubtreeIfNeeded()
        listScroll.move(to: spaceListOrigins[snapshot.spaces[index].id] ?? 0)
        revealSelection(animated: animatedReveal)
        refreshPointer()
        if notify { onShowSpace?(snapshot.spaces[index].id) }
    }

    public var urlFieldCheckFrame: NSRect { urlField.convert(urlField.bounds, to: nil) }
    public func clickURLForCheck() { urlField.performClick(nil) }
    public var urlHostForCheck: String { host.stringValue }
    public var urlFieldShowsPlaceholder: Bool { !placeholder.isHidden }
    public var urlFieldPlaceholderText: String { placeholder.stringValue }
    public var urlFieldShowsGear: Bool { !gearIcon.isHidden }
    public var urlFieldCopyLinkVisible: Bool { !copyLinkButton.isHidden }
    public var urlFieldSiteControlsVisible: Bool { !siteControlsButton.isHidden }
    public var urlFieldCopyLinkEnabled: Bool { copyLinkButton.isEnabled }
    public var urlFieldHostRightAligned: Bool {
        let label = hostClip.checkLabelFrame
        return label.minX < 0 && abs(label.maxX - hostClip.bounds.width) < 0.5
    }
    public var urlFieldHostHasLeadingFade: Bool { hostClip.checkHasFade }
    public var checkHostLabelFits: Bool {
        guard let cell = host.cell, !host.isHidden else { return false }
        let label = hostClip.checkLabelFrame
        return cell.cellSize.width <= label.width && hostClip.bounds.contains(label) && !hostClip.checkHasFade
    }
    public var checkHostLabelFrame: NSRect { hostClip.convert(hostClip.checkLabelFrame, to: nil) }
    public var checkHostClipFrame: NSRect { hostClip.convert(hostClip.bounds, to: nil) }
    public var checkHostLabelIntrinsicWidth: CGFloat { hostClip.checkLabelIntrinsicWidth }
    public var urlFieldPlaceholderLineBreakMode: NSLineBreakMode { placeholder.lineBreakMode }
    public var urlFieldCopyIsTick: Bool { copyLinkButton.checkImageIsTick() }
    public var urlFieldCopyButton: URLFieldButton { copyLinkButton }
    public var urlFieldSiteControlsButton: URLFieldButton { siteControlsButton }
    public var checkCopyButtonWindowFrame: NSRect { copyLinkButton.convert(copyLinkButton.bounds, to: nil) }
    public var checkURLFieldAccessibilityValue: String { urlField.accessibilityValue() as? String ?? "" }
    @objc private func editURLClicked() { onEditURL?() }
    @objc private func copySelectedLink() {
        guard let url = selectedURL else { return }
        copyLink(url)
    }
    private var selectedURL: String? {
        guard let space = snapshotSpace, let selectedID else { return nil }
        let rows = space.favorites + space.pinned + space.today
        guard rows.contains(where: { $0.id == selectedID }) else { return nil }
        let member = snapshot.selectedId.flatMap { id in rows.first { $0.id == id } }
        guard let member, Self.sidebarSelection(snapshot) == selectedID else { return rows.first { $0.id == selectedID }?.url }
        return focusedPane?.id == member.id ? focusedPane?.url : member.url
    }
    private func copyLink(_ url: String) {
        pasteboard.clearContents()
        guard pasteboard.setString(url, forType: .string) else { return }
        copiedGeneration += 1
        let generation = copiedGeneration
        copyLinkButton.showsCopied = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) { [weak self] in
            guard let self, self.copiedGeneration == generation else { return }
            self.copyLinkButton.showsCopied = false
        }
        onLinkCopied?()
    }
    public func copySelectedLinkForCommand() { copySelectedLink() }
    @objc private func retryHistory() { onRetryHistory?() }
    @objc private func dismissHistory() { onDismissHistory?() }
    public func showHistoryFailure(_ visible: Bool) {
        guard historyBanner.isHidden != !visible else { return }
        historyBanner.isHidden = !visible
        if visible, let profile = snapshotSpace?.profileName,
           historySession?.claimHistoryFailureAnnouncement(profile: profile) == true {
            checkHistoryAnnouncement?(historyTitle.stringValue)
            NSAccessibility.post(element: historyBanner, notification: .announcementRequested, userInfo: [.announcement: historyTitle.stringValue, .priority: NSAccessibilityPriorityLevel.high.rawValue])
        }
    }
    public func observeHistoryFailures(_ session: WorkspaceSession) {
        historySession = session
        if let profile = snapshotSpace?.profileName { showHistoryFailure(session.historyPurgeFailed(profile: profile)) }
        historyObserver = NotificationCenter.default.addObserver(forName: WorkspaceSession.historyPurgeChanged, object: nil, queue: .main) { [weak self, weak session] notification in
            guard let source = notification.object as? WorkspaceSession, source === session,
                  let profile = notification.userInfo?["profile"] as? String,
                  let visible = notification.userInfo?["visible"] as? Bool else { return }
            MainActor.assumeIsolated {
                guard let self, profile == self.snapshotSpace?.profileName else { return }
                self.showHistoryFailure(visible)
            }
        }
        onRetryHistory = { [weak session] in session?.retryHistoryPurges() }
        onDismissHistory = { [weak self, weak session] in
            guard let profile = self?.snapshotSpace?.profileName else { return }
            session?.dismissHistoryPurgeFailure(profile: profile)
        }
    }

    private func build() {
        wantsLayer = true
        layer?.masksToBounds = true
        library.onScroll = { [weak self] event, scroll in self?.handleSpaceScroll(event, from: scroll) ?? false }
        urlField.title = ""
        urlField.target = self
        urlField.action = #selector(editURLClicked)
        urlField.setAccessibilityLabel("Edit URL")
        host.font = .systemFont(ofSize: 13)
        host.lineBreakMode = .byTruncatingTail
        host.alignment = .left
        host.wantsLayer = true
        host.setAccessibilityElement(false)
        placeholder.font = .systemFont(ofSize: 13)
        placeholder.textColor = .placeholderTextColor
        placeholder.alignment = .left
        placeholder.lineBreakMode = .byTruncatingTail
        placeholder.isHidden = true
        placeholder.setAccessibilityElement(false)
        hostClip = URLFieldTextClipView(host: host, placeholder: placeholder)
        hostClip.translatesAutoresizingMaskIntoConstraints = false
        urlField.addSubview(hostClip)
        gearIcon.image = NSImage(systemSymbolName: "gearshape", accessibilityDescription: "Internal page")
        gearIcon.contentTintColor = .secondaryLabelColor
        gearIcon.imageScaling = .scaleProportionallyDown
        gearIcon.setAccessibilityElement(false)
        gearIcon.isHidden = true
        gearIcon.translatesAutoresizingMaskIntoConstraints = false
        urlField.addSubview(gearIcon)
        privateBadgeGlyph.image = PrivateMaskGlyph.image(size: 16)
        privateBadgeGlyph.contentTintColor = .secondaryLabelColor
        privateBadgeGlyph.imageScaling = .scaleProportionallyDown
        privateBadgeGlyph.setAccessibilityElement(false)
        privateBadgeGlyph.isHidden = true
        privateBadgeGlyph.translatesAutoresizingMaskIntoConstraints = false
        urlField.addSubview(privateBadgeGlyph)
        spaceNameRow.translatesAutoresizingMaskIntoConstraints = false
        spaceNameRow.menuProvider = { [weak self] in
            guard let self, let id = self.snapshotSpace?.id else { return nil }
            return self.spaceMenu(spaceID: id, anchor: self.spaceNameRow)
        }
        spaceNameRow.onToggle = { [weak self] in self?.toggleSection() }
        spaceNameRow.onRenameEnded = { [weak self] in self?.spaceRenameEnded() }
        copyLinkButton.target = self
        copyLinkButton.action = #selector(copySelectedLink)
        copyLinkButton.setAccessibilityLabel("Copy Link")
        copyLinkButton.translatesAutoresizingMaskIntoConstraints = false
        urlField.addSubview(copyLinkButton)

        siteControlsButton.target = self
        siteControlsButton.action = #selector(siteControlsClicked)
        siteControlsButton.setAccessibilityLabel("Site controls")
        siteControlsButton.toolTip = "Site controls"
        siteControlsButton.translatesAutoresizingMaskIntoConstraints = false
        urlField.addSubview(siteControlsButton)

        translationButton.target = self
        translationButton.action = #selector(openTranslationMenu)
        translationButton.setAccessibilityLabel("Translate Page")
        translationButton.translatesAutoresizingMaskIntoConstraints = false
        translationButton.isHidden = true
        urlField.addSubview(translationButton)
        passwordOfferButton.target = self
        passwordOfferButton.action = #selector(passwordOfferClicked)
        passwordOfferButton.translatesAutoresizingMaskIntoConstraints = false
        passwordOfferButton.showPasswordOffer(nil)
        urlField.addSubview(passwordOfferButton)

        inFieldActions.translatesAutoresizingMaskIntoConstraints = false
        inFieldActions.onOpen = { [weak self] item, button in self?.openExtension(item, from: button) }
        inFieldActions.onMenu = { [weak self] item, button in self?.extensionMenu(item, from: button) }
        urlField.addSubview(inFieldActions)

        actionsRow.onOpen = { [weak self] item, button in self?.openExtension(item, from: button) }
        actionsRow.onMenu = { [weak self] item, button in self?.extensionMenu(item, from: button) }

        favorites.orientation = .vertical
        favorites.spacing = 8
        favorites.alignment = .leading

        rows.orientation = .vertical
        rows.spacing = 0
        rows.alignment = .width
        rows.setAccessibilityElement(!isScrollPreview)
        rows.setAccessibilityRole(.list)
        rows.allAccessibilityChildren = { [weak self] in self?.listAccessibilityChildren() ?? [] }
        for (heading, label) in [
            (pinnedHeading, String(localized: "Pinned", table: "SidebarAccessibility")),
            (todayHeading, String(localized: "Today", table: "SidebarAccessibility")),
        ] {
            heading.setAccessibilityElement(true)
            heading.setAccessibilityRole(NSAccessibility.Role(rawValue: "AXHeading"))
            heading.setAccessibilityLabel(label)
            heading.setAccessibilityParent(rows)
        }
        for spacer in [aboveRows, belowRows] {
            spacer.translatesAutoresizingMaskIntoConstraints = false
            spacer.setAccessibilityHidden(true)
            rows.addArrangedSubview(spacer)
        }
        NSLayoutConstraint.activate([aboveRowsHeight, belowRowsHeight])

        let scroll = listScroll
        scroll.onRevealEnd = { [weak self] in self?.notifyAutoArchiveReady() }
        scroll.onBoundsChanged = { [weak self] in
            guard let self else { return }
            self.materializeRows()
            self.refreshRowColors()
            self.refreshPointer()
            if self.drag?.active == true && !self.dragSettling { self.resolveDrag() }
        }
        scroll.onViewportResized = { [weak self] in self?.materializeRows() }
        scroll.onScroll = { [weak self, weak scroll] event in self?.handleSpaceScroll(event, from: scroll) ?? false }
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        let document = FlippedView()
        document.addSubview(rows)
        scroll.documentView = document
        rows.translatesAutoresizingMaskIntoConstraints = false
        document.translatesAutoresizingMaskIntoConstraints = false


        spaceViewport.wantsLayer = true
        spaceViewport.layer?.masksToBounds = true
        spaceColumn.wantsLayer = true
        spaceColumn.orientation = .vertical
        spaceColumn.alignment = .leading
        spaceColumn.spacing = 0
        for view in [favorites, spaceNameRow, scroll] { spaceColumn.addArrangedSubview(view) }
        spaceColumn.setCustomSpacing(22, after: favorites)
        spaceColumn.translatesAutoresizingMaskIntoConstraints = false
        spaceViewport.addSubview(spaceColumn)

        dock.translatesAutoresizingMaskIntoConstraints = false
        bottomBar.addSubview(dock)
        NSLayoutConstraint.activate([
            dock.topAnchor.constraint(equalTo: bottomBar.topAnchor), dock.bottomAnchor.constraint(equalTo: bottomBar.bottomAnchor),
            bottomBar.heightAnchor.constraint(equalToConstant: SidebarMetrics.libraryButtonSize),
        ])
        historyRetryButton.title = "Try Again"
        historyRetryButton.isBordered = false
        historyRetryButton.contentTintColor = .labelColor
        historyRetryButton.font = .systemFont(ofSize: 12, weight: .semibold)
        historyRetryButton.target = self
        historyRetryButton.action = #selector(retryHistory)
        historyDismissButton.image = NSImage(systemSymbolName: "xmark", accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 12, weight: .medium))
        historyDismissButton.imagePosition = .imageOnly
        historyDismissButton.isBordered = false
        historyDismissButton.contentTintColor = .secondaryLabelColor
        historyDismissButton.setAccessibilityLabel("Dismiss")
        historyDismissButton.toolTip = "Dismiss"
        historyDismissButton.target = self
        historyDismissButton.action = #selector(dismissHistory)
        let warning = NSImageView()
        warning.image = NSImage(systemSymbolName: "exclamationmark.triangle", accessibilityDescription: nil)
        warning.contentTintColor = Self.historyWarningTint
        warning.setAccessibilityHidden(true)
        historyTitle.font = .systemFont(ofSize: 12, weight: .semibold)
        historyTitle.alignment = .left
        let historyMessage = NSTextField(wrappingLabelWithString: "Some history files could not be removed. Ararat will try again.")
        historyMessage.font = .systemFont(ofSize: 11)
        historyMessage.textColor = .secondaryLabelColor
        historyMessage.alignment = .left
        let retryRow = NSStackView()
        retryRow.alignment = .centerY
        retryRow.addView(historyRetryButton, in: .leading)
        historyTextColumn.orientation = .vertical
        historyTextColumn.alignment = .width
        historyTextColumn.spacing = 2
        for view in [historyTitle, historyMessage, retryRow] { historyTextColumn.addArrangedSubview(view) }
        historyTextColumn.setCustomSpacing(8, after: historyMessage)
        historyBanner.wantsLayer = true
        historyBanner.layer?.cornerRadius = SidebarMetrics.cornerRadius
        for view in [warning, historyTextColumn, historyDismissButton] {
            historyBanner.addSubview(view)
            view.translatesAutoresizingMaskIntoConstraints = false
        }
        NSLayoutConstraint.activate([
            warning.leadingAnchor.constraint(equalTo: historyBanner.leadingAnchor, constant: 8),
            warning.topAnchor.constraint(equalTo: historyBanner.topAnchor, constant: 8),
            warning.widthAnchor.constraint(equalToConstant: 16),
            warning.heightAnchor.constraint(equalToConstant: 16),
            historyTitle.widthAnchor.constraint(equalTo: historyTextColumn.widthAnchor),
            historyTextColumn.leadingAnchor.constraint(equalTo: historyBanner.leadingAnchor, constant: 32),
            historyTextColumn.trailingAnchor.constraint(equalTo: historyBanner.trailingAnchor, constant: -32),
            historyTextColumn.topAnchor.constraint(equalTo: historyBanner.topAnchor, constant: 8),
            historyTextColumn.bottomAnchor.constraint(equalTo: historyBanner.bottomAnchor, constant: -8),
            historyDismissButton.trailingAnchor.constraint(equalTo: historyBanner.trailingAnchor, constant: -4),
            historyDismissButton.topAnchor.constraint(equalTo: historyBanner.topAnchor, constant: 4),
            historyDismissButton.widthAnchor.constraint(equalToConstant: 24),
            historyDismissButton.heightAnchor.constraint(equalToConstant: 24),
        ])
        historyBanner.isHidden = true
        let column = NSStackView(views: [urlField, actionsRow, spaceViewport, historyBanner, mediaCard, bottomBar])
        mainColumn = column
        column.orientation = .vertical
        column.alignment = .leading
        column.spacing = 0
        column.setCustomSpacing(8, after: urlField)
        column.setCustomSpacing(8, after: actionsRow)
        column.setCustomSpacing(10, after: spaceViewport)
        column.setCustomSpacing(8, after: historyBanner)
        column.setCustomSpacing(6, after: mediaCard)
        column.edgeInsets = NSEdgeInsets(top: 46, left: 8, bottom: 8, right: 8)
        addSubview(column)
        column.translatesAutoresizingMaskIntoConstraints = false
        favoritesHeight = favorites.heightAnchor.constraint(equalToConstant: 0)
        actionsHeight = actionsRow.heightAnchor.constraint(equalToConstant: 0)
        hostTrailingToActions = [hostClip].map {
            $0.trailingAnchor.constraint(equalTo: inFieldActions.leadingAnchor, constant: -4)
        }
        inFieldActionsWidth = inFieldActions.widthAnchor.constraint(equalToConstant: 0)
        hostTrailingToCopy = [hostClip].map {
            $0.trailingAnchor.constraint(equalTo: passwordOfferButton.leadingAnchor, constant: -4)
        }
        hostTrailingToEdge = [hostClip].map {
            $0.trailingAnchor.constraint(equalTo: urlField.trailingAnchor, constant: -SidebarView.fieldTextInset)
        }
        passwordOfferWidth = passwordOfferButton.widthAnchor.constraint(equalToConstant: 0)
        passwordOfferSpacing = passwordOfferButton.trailingAnchor.constraint(equalTo: translationButton.leadingAnchor)
        translationWidth = translationButton.widthAnchor.constraint(equalToConstant: 0)
        translationSpacing = translationButton.trailingAnchor.constraint(equalTo: copyLinkButton.leadingAnchor)
        NSLayoutConstraint.activate([
            column.leadingAnchor.constraint(equalTo: leadingAnchor),
            column.trailingAnchor.constraint(equalTo: trailingAnchor),
            column.topAnchor.constraint(equalTo: topAnchor),
            column.bottomAnchor.constraint(equalTo: bottomAnchor),
            urlField.widthAnchor.constraint(equalTo: column.widthAnchor, constant: -16),
            actionsRow.widthAnchor.constraint(equalTo: urlField.widthAnchor),
            actionsHeight,
            mediaCard.widthAnchor.constraint(equalTo: urlField.widthAnchor),
            bottomBar.widthAnchor.constraint(equalTo: urlField.widthAnchor),
            historyBanner.widthAnchor.constraint(equalTo: urlField.widthAnchor),
            urlField.heightAnchor.constraint(equalToConstant: 36),
            privateBadgeGlyph.centerYAnchor.constraint(equalTo: urlField.centerYAnchor),
            privateBadgeGlyph.widthAnchor.constraint(equalToConstant: 16),
            privateBadgeGlyph.heightAnchor.constraint(equalToConstant: 16),
            gearIcon.centerYAnchor.constraint(equalTo: urlField.centerYAnchor),
            gearIcon.widthAnchor.constraint(equalToConstant: 16),
            gearIcon.heightAnchor.constraint(equalToConstant: 16),
            hostClip.centerYAnchor.constraint(equalTo: urlField.centerYAnchor),
            hostClip.heightAnchor.constraint(equalToConstant: URLFieldTextClipView.height),
            inFieldActions.trailingAnchor.constraint(equalTo: passwordOfferButton.leadingAnchor, constant: -4),
            inFieldActions.centerYAnchor.constraint(equalTo: urlField.centerYAnchor),
            inFieldActions.heightAnchor.constraint(equalToConstant: 24),
            inFieldActionsWidth!,

            copyLinkButton.trailingAnchor.constraint(equalTo: siteControlsButton.leadingAnchor, constant: -4),
            copyLinkButton.centerYAnchor.constraint(equalTo: urlField.centerYAnchor),
            copyLinkButton.widthAnchor.constraint(equalToConstant: 24),
            copyLinkButton.heightAnchor.constraint(equalToConstant: 24),
            translationWidth,
            translationSpacing,
            translationButton.centerYAnchor.constraint(equalTo: urlField.centerYAnchor),
            translationButton.heightAnchor.constraint(equalToConstant: 24),
            passwordOfferWidth,
            passwordOfferSpacing,
            passwordOfferButton.centerYAnchor.constraint(equalTo: urlField.centerYAnchor),
            passwordOfferButton.heightAnchor.constraint(equalToConstant: 24),
            siteControlsButton.trailingAnchor.constraint(equalTo: urlField.trailingAnchor, constant: -4),
            siteControlsButton.centerYAnchor.constraint(equalTo: urlField.centerYAnchor),
            siteControlsButton.widthAnchor.constraint(equalToConstant: 24),
            siteControlsButton.heightAnchor.constraint(equalToConstant: 24),
            spaceViewport.widthAnchor.constraint(equalTo: urlField.widthAnchor),
            spaceColumn.leadingAnchor.constraint(equalTo: spaceViewport.leadingAnchor),
            spaceColumn.trailingAnchor.constraint(equalTo: spaceViewport.trailingAnchor),
            spaceColumn.topAnchor.constraint(equalTo: spaceViewport.topAnchor),
            spaceColumn.bottomAnchor.constraint(equalTo: spaceViewport.bottomAnchor),
            favorites.widthAnchor.constraint(equalTo: urlField.widthAnchor),
            favoritesHeight,
            spaceNameRow.widthAnchor.constraint(equalTo: urlField.widthAnchor),
            scroll.widthAnchor.constraint(equalTo: urlField.widthAnchor),
            rows.leadingAnchor.constraint(equalTo: document.leadingAnchor),
            rows.topAnchor.constraint(equalTo: document.topAnchor),
            rows.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
            document.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
            document.heightAnchor.constraint(greaterThanOrEqualTo: rows.heightAnchor),
        ])
        privateBadgeLeading = privateBadgeGlyph.leadingAnchor.constraint(equalTo: urlField.leadingAnchor, constant: SidebarView.fieldTextInset)
        gearLeadingDefault = gearIcon.leadingAnchor.constraint(equalTo: urlField.leadingAnchor, constant: SidebarView.fieldTextInset)
        gearLeadingAfterBadge = gearIcon.leadingAnchor.constraint(equalTo: privateBadgeGlyph.trailingAnchor, constant: SidebarView.fieldGlyphGap)
        textLeadingDefault = [hostClip].map { $0.leadingAnchor.constraint(equalTo: urlField.leadingAnchor, constant: SidebarView.fieldTextInset) }
        textLeadingAfterBadge = [hostClip].map { $0.leadingAnchor.constraint(equalTo: privateBadgeGlyph.trailingAnchor, constant: SidebarView.fieldGlyphGap) }
        textLeadingAfterGear = [hostClip].map { $0.leadingAnchor.constraint(equalTo: gearIcon.trailingAnchor, constant: SidebarView.fieldGlyphGap) }
        privateBadgeLeading.isActive = false
        gearLeadingDefault.isActive = true
        gearLeadingAfterBadge.isActive = false
        textLeadingDefault.forEach { $0.isActive = true }
        textLeadingAfterBadge.forEach { $0.isActive = false }
        textLeadingAfterGear.forEach { $0.isActive = false }
        library.isHidden = true
        updateLibrary()
        library.autoresizingMask = [.width, .height]
        library.onRestore = { [weak self] id in self?.onRestore?(id) }
        library.onNewSpace = { [weak self] directory in
            guard let self, !self.privateWindow,
                  self.snapshot.spacelessArchives.contains(where: { $0.profile.directory == directory }) else { return }
            self.setCreateSpaceOpen(true)
            self.creation.choose(from: self.snapshot.profiles, preferred: directory)
        }
        library.onClearArchive = { [weak self] in self?.onClearArchive?() }
        library.onDelete = { [weak self] id in self?.onArchiveDelete?(id) }
        library.onExit = { [weak self] in self?.setLibraryOpen(false) }
        libraryButton.image = NSImage(systemSymbolName: "books.vertical", accessibilityDescription: "Library")?.withSymbolConfiguration(.init(pointSize: SidebarMetrics.libraryIconSize, weight: .regular))
        libraryButton.imagePosition = .imageOnly
        libraryButton.isBordered = false
        libraryButton.wantsLayer = true
        libraryButton.target = self
        libraryButton.action = #selector(libraryButtonClicked(_:))
        libraryButton.toolTip = "Library"
        libraryButton.setAccessibilityLabel("Library")
        libraryButton.translatesAutoresizingMaskIntoConstraints = false
        addSubview(libraryButton)
        NSLayoutConstraint.activate([
            libraryButton.leadingAnchor.constraint(equalTo: leadingAnchor, constant: SidebarMetrics.libraryButtonLeading),
            libraryButton.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -SidebarMetrics.libraryButtonBottom),
            libraryButton.widthAnchor.constraint(equalToConstant: SidebarMetrics.libraryButtonSize),
            libraryButton.heightAnchor.constraint(equalToConstant: SidebarMetrics.libraryButtonSize),
        ])
        creation.autoresizingMask = [.width, .height]
        creation.onCreate = { [weak self] name in self?.onCreateSpace?(name, self?.creation.directory) }
        creation.onCancel = { [weak self] in self?.setCreateSpaceOpen(false) }
        creation.active = false
        newSpaceMenu.delegate = self
        newSpaceMenu.autoenablesItems = false
        let newFolder = newSpaceMenu.addItem(withTitle: "New Folder", action: #selector(newFolder(_:)), keyEquivalent: "")
        newFolder.target = self
        let newSpace = newSpaceMenu.addItem(withTitle: "New Space", action: #selector(showCreateSpace(_:)), keyEquivalent: "")
        newSpace.target = self
        newSpaceMenu.removeItem(newSpace)
        newSpaceMenu.insertItem(newSpace, at: 0)
        plusButton.image = NSImage(systemSymbolName: "plus", accessibilityDescription: "New Space")?.withSymbolConfiguration(.init(pointSize: SidebarMetrics.libraryIconSize, weight: .regular))
        plusButton.imagePosition = .imageOnly
        plusButton.isBordered = false
        plusButton.target = self
        plusButton.action = #selector(showNewSpaceMenu(_:))
        plusButton.toolTip = "New Space"
        plusButton.setAccessibilityLabel("New Space menu")
        plusButton.translatesAutoresizingMaskIntoConstraints = false
        addSubview(plusButton)
        NSLayoutConstraint.activate([
            plusButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -SidebarMetrics.createSpacePlusTrailing),
            plusButton.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -SidebarMetrics.libraryButtonBottom),
            plusButton.widthAnchor.constraint(equalToConstant: SidebarMetrics.libraryButtonSize),
            plusButton.heightAnchor.constraint(equalToConstant: SidebarMetrics.libraryButtonSize),
            dock.leadingAnchor.constraint(equalTo: libraryButton.trailingAnchor),
            dock.trailingAnchor.constraint(equalTo: plusButton.leadingAnchor),
        ])
        addSubview(pullIndicator)
    }

    isolated deinit {
        if let historyObserver { NotificationCenter.default.removeObserver(historyObserver) }
        if let clickMonitor { removeClickMonitor(clickMonitor) }
        endDragEvents()
        tooltip.dismiss()
    }

    override public func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        deferredFocus.cancel()
        scrollGestureActive = false
        gestureExpiryTimer?.invalidate()
        gestureExpiryTimer = nil
        cancelMomentumQuiet()
        if window == nil, drag != nil {
            cancelDrag(animated: false)
            if drag != nil { settleDrag(accepted: false, animated: false) }
        }
        if let clickMonitor { removeClickMonitor(clickMonitor); self.clickMonitor = nil }
        tooltip.dismiss()
        guard window != nil && !isScrollPreview else {
            if !isScrollPreview { clearScrollPresentation() }
            preparedScrollPreviews.removeAll()
            wheelMotionTrace?.finish("window-detached")
            wheelMotionTrace?.stopSampling()
            return
        }
        tooltip.capture(in: self)
        scheduleScrollPrebuild()
        clickMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] event in
            MainActor.assumeIsolated {
                if event.window === self?.window {
                    self?.tooltip.dismiss()
                }
            }
            return event
        }
    }

    override public func viewDidEndLiveResize() {
        super.viewDidEndLiveResize()
        scheduleScrollPrebuild()
    }

    override public func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override public func mouseMoved(with event: NSEvent) { refreshPointer() }
    override public func mouseEntered(with event: NSEvent) { refreshPointer() }
    override public func mouseExited(with event: NSEvent) { tooltip.update(target: nil, point: nil) }

    func refreshPointer() {
        guard drag?.active != true && !dragSettling else { tooltip.dismiss(); return }
        for row in rowViews.values { row.refreshHover() }
        let point = window?.isKeyWindow == true ? window?.mouseLocationOutsideOfEventStream : nil
        let hit = point.flatMap { point in
            guard let root = window?.contentView else { return nil as NSView? }
            return root.hitTest(root.superview?.convert(point, from: nil) ?? point)
        }
        tooltip.update(target: tooltipTarget(for: hit), point: point)
    }

    func tooltipTarget(for hit: NSView?) -> NSView? {
        guard let hit else { return nil }
        let target = tooltip.target(at: hit)
        // The downloads popover sits over the Library button; its bubble would cover the popover.
        if target === libraryButton, downloadsPopover?.isOpen == true { return nil }
        guard let id = renamingID else { return target }
        return target === rowViews[id] || target === favoriteTiles[id] ? nil : target
    }

    override public func layout() {
        let work = SpaceWheelWork()
        defer { work?.end("sidebar-layout") }
        super.layout()
        wheelDrawnRow?.frame = NSRect(x: 0, y: spaceColumn.bounds.midY, width: spaceColumn.bounds.width, height: 4)
        library.frame = bounds
        libraryButton.libraryFill.frame = CGRect(x: 0, y: (libraryButton.bounds.height - 24) / 2, width: libraryButton.bounds.width, height: 24)
        refreshBottomGlyphs()
        creation.frame = bounds
        pullIndicator.frame = bounds
        dock.layoutSubtreeIfNeeded()
        if bounds.width != laidOutSidebarWidth {
            finishRowMotion()
            if showingScrollPages { spaceScroll.cancelGesture() }
            clearScrollPresentation(drainSnapshots: false)
            laidOutSidebarWidth = bounds.width
        }
        let columns = SidebarDragMetrics.favoriteColumns(sidebarWidth: bounds.width)
        if columns != favoriteColumns {
            favoriteColumns = columns
            reloadFavorites()
        }
        actionsRow.columns = columns
        updateExtensionLayout()
        hostClip.needsLayout = true
        hostClip.layoutSubtreeIfNeeded()
        materializeRows()
        if window?.inLiveResize == false { scheduleScrollPrebuild() }
    }

    private func updateExtensionLayout() {
        guard let hostWidth = urlFieldValueWidth() else { return }
        let pinned = extensionActions.filter(\.pinned)
        let actionsWidth = pinned.isEmpty ? 0 : CGFloat(pinned.count) * 24 + CGFloat(pinned.count - 1) * 4
        // Arc keeps the pinned actions in the URL field while the host keeps 64 pt (§7); below
        // that all of them move to the overflow rows on the favourites' columns.
        let inField = !pinned.isEmpty && hostWidth - 4 - actionsWidth >= 64
        inFieldActions.isHidden = !inField
        actionsRow.isHidden = inField || pinned.isEmpty
        actionsHeight.constant = actionsRow.isHidden ? 0 : actionsRow.requiredHeight
        let buttonsHidden = copyLinkButton.isHidden && siteControlsButton.isHidden
        hostTrailingToActions.forEach { $0.isActive = inField }
        hostTrailingToCopy.forEach { $0.isActive = !inField && !buttonsHidden }
        hostTrailingToEdge.forEach { $0.isActive = !inField && buttonsHidden }
        if !inField, !pinned.isEmpty { actionsRow.needsLayout = true }
    }

    /// D5: the badge and the internal-page gear share the field's leading area; the text starts
    /// after whichever prefix is visible.
    private func updateFieldContentLayout() {
        guard privateBadgeGlyph.superview != nil else { return }
        let badge = !privateBadgeGlyph.isHidden
        let gear = !gearIcon.isHidden
        privateBadgeLeading.isActive = badge
        gearLeadingDefault.isActive = !badge
        gearLeadingAfterBadge.isActive = badge
        textLeadingDefault.forEach { $0.isActive = !badge && !gear }
        textLeadingAfterBadge.forEach { $0.isActive = badge && !gear }
        textLeadingAfterGear.forEach { $0.isActive = gear }
        updateExtensionLayout()
    }

    // The field's text geometry, derived once: the 8 pt step inset, a 16 pt glyph plus an 8 pt
    // gap, and the Copy Link/site-controls cluster (gaps 4, buttons 24).
    private static let fieldTextInset: CGFloat = 8
    private static let fieldGlyphGap: CGFloat = 8
    private static let fieldGlyphSize: CGFloat = 16
    private static let fieldGlyphStep: CGFloat = fieldGlyphSize + fieldGlyphGap
    private static let fieldButtonCluster: CGFloat = 4 + 24 + 4 + 24 + 4

    private func urlFieldValueWidth() -> CGFloat? {
        urlField.layoutSubtreeIfNeeded()
        guard urlField.bounds.width > 0 else { return nil }
        // S4: the text starts after whichever leading prefix is visible (one glyph step each).
        let prefix: CGFloat = (privateBadgeGlyph.isHidden ? 0 : Self.fieldGlyphStep)
            + (gearIcon.isHidden ? 0 : Self.fieldGlyphStep)
        // With no buttons (no tab) the text area runs to the same inset on the right.
        let trailing = copyLinkButton.isHidden && siteControlsButton.isHidden
            ? Self.fieldTextInset : Self.fieldButtonCluster
        let passwordOffer: CGFloat = passwordOfferButton.isHidden ? 0 : 28
        return urlField.bounds.width - Self.fieldTextInset - trailing - prefix - passwordOffer - (translationButton.isHidden ? 0 : 28)
    }

    private func updateExtensionActions() {
        let pinned = extensionActions.filter(\.pinned)
        inFieldActions.update(items: pinned)
        actionsRow.update(items: pinned)
        inFieldActionsWidth?.constant = ExtensionActionsStrip.width(for: pinned.count)
        needsLayout = true
        layoutSubtreeIfNeeded()
    }

    @objc private func siteControlsClicked() {
        onSiteControls?(siteControlsButton.convert(siteControlsButton.bounds, to: nil))
    }

    @objc private func passwordOfferClicked() { onPasswordOffer?() }

    private func openExtension(_ item: ExtensionActionItem, from button: ExtensionActionButton) {
        let anchor = button.anchorInWindow
        onExtensionAnchor?(anchor)
        onExtensionAction?(item)
    }

    private func extensionMenu(_ item: ExtensionActionItem, from button: ExtensionActionButton) -> NSMenu? {
        onExtensionAnchor?(button.anchorInWindow)
        return onExtensionMenu?(item)
    }

    public var checkSiteControlsFrame: NSRect { convert(siteControlsButton.bounds, from: siteControlsButton) }
    public var checkSiteControlsDot: Bool { siteControlsButton.showsBlockedDot }
    public func checkClickSiteControls() { siteControlsButton.performClick(nil) }
    public var checkInFieldActionIDs: [String] { inFieldActions.isHidden ? [] : inFieldActions.checkItems }
    public var checkActionLabelsComplete: Bool {
        inFieldActions.isHidden ? actionsRow.checkLabelsComplete : inFieldActions.checkLabelsComplete
    }
    public var checkRowActionIDs: [String] { actionsRow.isHidden ? [] : actionsRow.items.map(\.id) }
    public var checkActionsRowFrame: NSRect { convert(actionsRow.bounds, from: actionsRow) }
    public var checkActionsRowHeight: CGFloat { actionsRow.isHidden ? 0 : actionsRow.checkRowHeight }
    public var checkURLFieldCopyFrame: NSRect { copyLinkButton.frame }
    public var checkInFieldActionsFrame: NSRect { inFieldActions.frame }
    public var checkSpaceViewportFrame: NSRect { convert(spaceViewport.bounds, from: spaceViewport) }
    public var checkInFieldFrames: [String: NSRect] { inFieldActions.checkFrames }
    public var checkDefaultWidth: CGFloat { SidebarMetrics.defaultWidth }
    /// The 32 pt tile width the overflow row uses: the favourites' column pitch for the
    /// sidebar's current width.
    public var checkActionTileExpectedWidth: CGFloat {
        let width = bounds.width - 16
        let columns = SidebarDragMetrics.favoriteColumns(sidebarWidth: bounds.width)
        return (width + 8) / CGFloat(columns) - 8
    }
    public var checkSiteControlsButton: SiteControlsButton { siteControlsButton }
    public func checkActionButton(_ id: String) -> ExtensionActionButton? {
        if !inFieldActions.isHidden, let button = inFieldActions.checkButton(id) { return button }
        return actionsRow.checkButton(id)
    }
    public func checkExtensionMenu(_ id: String) -> NSMenu? {
        guard let item = extensionActions.first(where: { $0.id == id }) else { return nil }
        // An unpinned action has no URL-field button; the menu still exists, anchored at the
        // URL field (it is the container's extensions menu entry in the product).
        if let button = checkActionButton(id) {
            onExtensionAnchor?(button.anchorInWindow)
        } else {
            onExtensionAnchor?(urlField.convert(urlField.bounds, to: nil))
        }
        return onExtensionMenu?(item)
    }
    public func checkPerformMenuCommand(_ id: String, title: String) -> Bool {
        guard let menu = checkExtensionMenu(id), let item = menu.items.first(where: { $0.title == title }),
              item.isEnabled, let action = item.action else { return false }
        return NSApp.sendAction(action, to: item.target, from: item)
    }
    public func checkPerformExtensionAction(_ id: String) {
        guard let item = extensionActions.first(where: { $0.id == id }), let button = checkActionButton(id) else { return }
        openExtension(item, from: button)
    }

    // MARK: p4checks — the row menu, the Library page and the downloads popover through their controls

    /// The menu a row's right click builds: the same closure the row view and the favourite tile run.
    public func checkRowMenu(id: String) -> NSMenu? {
        if let view = rowViews[id] { return view.menuProvider?(nil) }
        return favoriteTiles[id]?.menuProvider?()
    }
    public func checkRowMenuTitles(id: String) -> [String] {
        checkRowMenu(id: id)?.items.filter { !$0.isSeparatorItem }.map(\.title) ?? []
    }
    /// Runs a row menu item's own action, the target the pointer's menu click runs.
    public func checkPerformRowMenuCommand(id: String, title: String) -> Bool {
        guard let menu = checkRowMenu(id: id), let item = menu.items.first(where: { $0.title == title }),
              item.isEnabled, let action = item.action else { return false }
        return NSApp.sendAction(action, to: item.target, from: item)
    }
    /// The Library's archive row buttons (restore and delete), pressed through the row.
    public func checkPressClearArchive() -> Bool {
        guard libraryOpen, library.clearArchiveButton.isEnabled else { return false }
        library.clearArchiveButton.performClick(nil)
        return true
    }
    public func checkPressArchiveRowButton(id: String, restore: Bool) -> Bool {
        library.checkPressEntryButton(id: id, restore: restore)
    }
    /// The Library or Downloads page's back arrow.
    public func checkPressLibraryBack() -> Bool { library.checkPressBack() }
    /// The downloads popover's row button for an action (`open`, `cancel`, `remove`, …).
    public func checkPressDownloadsRowButton(action: String, id: String) -> Bool {
        guard downloadsCheckEnabled else { return false }
        return downloadsPopover?.checkPress(action: action, id: id) ?? false
    }
    /// Whether a Library row is on the page; the row leaves it after a delete.
    public func checkLibraryRowPresent(id: String) -> Bool {
        library.filteredEntries.contains { $0.id == id }
    }
    public var checkArchiveEmptyStateVisible: Bool { libraryOpen && library.archiveEmptyStateVisible }
    override public func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateDockSelection()
    }

    private struct RenderContext {
        let snapshot: WorkspaceSnapshot
        let space: SpaceSnapshot?
        let selection: String?
    }

    private var renderContext: RenderContext {
        RenderContext(snapshot: snapshot, space: snapshotSpace, selection: selectedID)
    }

    private var renderedURL: URLFieldContent?

    public struct WorkCountsForCheck: Equatable {
        public fileprivate(set) var rowColorPasses = 0
        public fileprivate(set) var reloads = 0
        public fileprivate(set) var statusSweeps = 0
        public fileprivate(set) var rowOrderChanges = 0

        public init() {}
    }

    public var workCountsForCheck: WorkCountsForCheck?

    private func reload() {
        workCountsForCheck?.reloads += 1
        traceSpaceWheelMotion("row-rebuild")
        defer { traceSpaceWheelMotion("row-rebuild-end") }
        renderSidebar()
    }

    private func renderSidebar(previous: RenderContext? = nil) {
        let work = SpaceWheelWork()
        defer { work?.end("sidebar-render") }
        let space = snapshotSpace
        mainColumn.isHidden = libraryOpen || createSpaceOpen || noSpaceArchive != nil
        newSpaceMenu.item(withTitle: "New Folder")?.isEnabled = space != nil
        let oldSpace = previous?.space
        let spaceChanged = previous == nil || oldSpace?.id != space?.id
        if let row = wheelDrawnRow {
            row.space = spaceIndex
            if row.superview == nil { spaceColumn.addSubview(row) }
        }
        if spaceChanged {
            if let session = historySession, let profile = space?.profileName {
                showHistoryFailure(session.historyPurgeFailed(profile: profile))
            }
            if space?.id != hintSpaceID {
                pendingPinHint = nil
                rowViews.values.forEach { $0.hideRenameHint("space-change") }
                hintSpaceID = space?.id
            }
        }
        if previous?.snapshot != snapshot { lookSettings?.update(snapshot: snapshot) }
        let nameChanged = spaceChanged || oldSpace?.icon != space?.icon || oldSpace?.title != space?.title ||
            oldSpace?.pinnedCollapsed != space?.pinnedCollapsed
        if nameChanged {
            spaceNameRow.space = space
            tooltip.capture(in: spaceNameRow)
            rows.setAccessibilityLabel(space.map { String(localized: "\($0.title) sidebar", table: "SidebarAccessibility") }
                ?? String(localized: "Sidebar"))
        }
        let pins = space?.pinned ?? []
        let today = space?.today ?? []
        let favorites = space?.favorites ?? []
        let selected = (favorites + pins + today).contains { $0.id == selectedID }
        updateURLField(URLFieldContent(url: selected ? selectedURL : nil, hasTab: selected), force: previous == nil)

        let favoritesChanged = spaceChanged || oldSpace?.favorites != space?.favorites
        if favoritesChanged { reloadFavorites() }
        let listChanged = spaceChanged || oldSpace?.pinned != space?.pinned || oldSpace?.today != space?.today
        let selectionChanged = previous?.selection != selectedID || previous?.snapshot.selectedId != snapshot.selectedId
        if listChanged || selectionChanged {
            reconcileRows(pinned: pins, today: today)
        }
        let dockChanged = previous.map {
            !$0.snapshot.spaces.elementsEqual(snapshot.spaces) {
                $0.id == $1.id && $0.title == $1.title && $0.icon == $1.icon && $0.look == $1.look
            }
        } ?? true
        if spaceChanged || dockChanged {
            updateSpaceDock()
            tooltip.capture(in: dock)
        }
        if previous?.snapshot.archive != snapshot.archive || previous?.snapshot.spacelessArchives != snapshot.spacelessArchives {
            updateLibrary()
        }
        if libraryOpen, let previous {
            func profile(_ view: WorkspaceSnapshot) -> String? {
                view.spaces.first { $0.id == view.shownSpaceId }?.profileKey
            }
            if profile(previous.snapshot) != profile(snapshot) { library.archiveProfileChanged() }
        }
        if previous == nil { tooltip.capture(in: self) }
        if listChanged || selectionChanged { showPendingPinHint() }
        if listChanged || favoritesChanged { onFaviconRowsChanged?() }
        if spaceChanged || oldSpace?.look != space?.look { refreshLook() }
    }

    private func updateURLField(_ content: URLFieldContent, force: Bool) {
        guard force || renderedURL != content else { return }
        renderedURL = content
        copyLinkButton.isEnabled = content.canCopy
        copyLinkButton.isHidden = content.hidesButtons
        siteControlsButton.isHidden = content.hidesButtons
        updateTranslationButton()
        updatePasswordOffer()
        host.stringValue = content.text
        host.isHidden = content.showsPlaceholder
        placeholder.isHidden = !content.showsPlaceholder
        gearIcon.isHidden = !content.showsGear
        urlField.setAccessibilityValue(content.accessibilityValue)
        updateFieldContentLayout()
        hostClip.fadesStart = content.isHost
        hostClip.needsLayout = true
        hostClip.layoutSubtreeIfNeeded()
    }

    private func reconcileRows(pinned: [Row], today: [Row]) {
        rowLayout = SidebarListLayout(pinned: pinned, today: today, showNewTab: newTabRowShown)
        offscreenRows = offscreenRows.filter { rowLayout.rowIndices[$0.key] != nil }
        todayDivider.onClear = { [weak self] in self?.onClearToday?() }
        materializeRows(force: true)
    }

    private func materializeRows(force: Bool = false) {
        guard !updatingRowRange else { return }
        let viewport = listScroll.contentView.bounds
        let viewportHeight = viewport.height > 0 ? viewport.height : max(bounds.height, 8 * SidebarMetrics.rowHeight)
        let range = rowLayout.visibleRange(origin: viewport.minY, height: viewportHeight)
        guard force || range != renderedRange else { return }
        updatingRowRange = true
        defer { updatingRowRange = false }
        renderedRange = range
        let entries = rowLayout.entries[range]
        let ids = Set(entries.compactMap { entry -> String? in
            if case .row(let row, _) = entry.item { return row.id }
            return nil
        })
        for id in Array(rowViews.keys) where !ids.contains(id) {
            if renamingID == id, let view = rowViews[id] {
                // Removing the editor from its window would commit a rename during scrolling.
                if let frame = listRowFrame(id), let document = listScroll.documentView {
                    rows.removeArrangedSubview(view)
                    view.frame = rows.convert(frame, from: document)
                    continue
                }
                view.finishRename(commit: true)
                renamingID = nil
            }
            removeRow(id: id)
        }
        for id in Array(noTabsRows.keys) where !ids.contains(id) {
            noTabsRows.removeValue(forKey: id)?.removeFromSuperview()
        }
        splitOwners.removeAll(keepingCapacity: true)
        var hasDivider = false
        var hasNewTab = false
        let visible: [NSView] = entries.map { entry in
            switch entry.item {
            case .row(let row, let pinned):
                return listView(for: row, pinned: pinned)
            case .divider:
                hasDivider = true
                return todayDivider
            case .newTab:
                hasNewTab = true
                return newTabRow
            }
        }
        if !hasDivider { todayDivider.removeFromSuperview() }
        if !hasNewTab { newTabRow.removeFromSuperview() }
        aboveRowsHeight.constant = entries.first?.minY ?? 0
        belowRowsHeight.constant = rowLayout.height - (entries.last?.maxY ?? 0)
        arrange([aboveRows] + visible + [belowRows], in: rows)
        if !force {
            rows.layoutSubtreeIfNeeded()
            onFaviconRowsChanged?()
        }
    }

    func listRowFrame(_ id: String) -> NSRect? {
        guard let index = rowLayout.rowIndices[id] else { return nil }
        return rowLayout.entries[index].frame(width: listScroll.contentView.bounds.width)
    }

    private func focusClippedRow(nextTo id: String, backwards: Bool) -> Bool {
        guard let index = rowLayout.rowIndices[id], let window else { return false }
        let step = backwards ? -1 : 1
        let viewport = listScroll.contentView.bounds
        for next in stride(from: index + step, to: backwards ? -1 : rowLayout.entries.count, by: step) {
            let entry = rowLayout.entries[next]
            let frame = entry.frame(width: viewport.width)
            switch entry.item {
            case .row(let row, _) where row.kind != .noTabs:
                guard !viewport.contains(frame) else { return false }
                listScroll.reveal(frame, animated: false)
                return rowViews[row.id].map { window.makeFirstResponder($0) } ?? false
            case .newTab:
                guard !viewport.contains(frame) else { return false }
                listScroll.reveal(frame, animated: false)
                return window.makeFirstResponder(newTabRow)
            case .divider:
                guard !viewport.contains(frame) else { return false }
                listScroll.reveal(frame, animated: false)
                return window.makeFirstResponder(todayDivider.clearButton)
            default: continue
            }
        }
        return false
    }

    private func listAccessibilityChildren() -> [Any] {
        guard !isScrollPreview else { return [] }
        var children: [Any] = []
        var hasPinnedHeading = false
        var hasTodayHeading = false
        func appendHeading(_ heading: NSAccessibilityElement, at entry: SidebarListLayout.Entry) {
            if let document = listScroll.documentView {
                heading.setAccessibilityFrameInParentSpace(rows.convert(entry.frame(width: rows.bounds.width), from: document))
            }
            children.append(heading)
        }
        for entry in rowLayout.entries {
            switch entry.item {
            case .divider:
                appendHeading(todayHeading, at: entry)
                hasTodayHeading = true
                children.append(todayDivider.clearButton)
            case .newTab:
                if !hasTodayHeading { appendHeading(todayHeading, at: entry) }
                children.append(newTabRow)
            case .row(let row, let pinned):
                if pinned && !hasPinnedHeading {
                    appendHeading(pinnedHeading, at: entry)
                    hasPinnedHeading = true
                }
                if let view = rowViews[row.id] ?? noTabsRows[row.id] {
                    children.append(view)
                    continue
                }
                let id = row.id
                let element: SidebarOffscreenRow
                if let cached = offscreenRows[id] {
                    element = cached
                } else {
                    let activate: @MainActor @Sendable () -> Bool = { [weak self] in
                        self?.selectRow(id: id) ?? false
                    }
                    element = SidebarOffscreenRow(reveal: { [weak self] in
                        guard let self, let frame = self.listRowFrame(id) else { return false }
                        self.listScroll.reveal(frame, animated: false)
                        return true
                    }, activate: row.kind == .noTabs ? nil : activate)
                    offscreenRows[id] = element
                }
                element.setAccessibilityParent(rows)
                element.setAccessibilityRole(row.kind == .noTabs ? .staticText : .button)
                element.setAccessibilityLabel(row.kind == .noTabs ? "No tabs" : row.title)
                element.setAccessibilitySelected(id == selectedID)
                if let document = listScroll.documentView {
                    element.setAccessibilityFrameInParentSpace(rows.convert(entry.frame(width: rows.bounds.width), from: document))
                }
                children.append(element)
            }
        }
        return children
    }

    private func updateSpaceDock() {
        if !privateWindow, dock.subviews.compactMap({ ($0 as? SpaceDockButton)?.spaceID }) != snapshot.spaces.map(\.id) {
            dockLookPopover.performClose(nil)
            dock.subviews.forEach { $0.removeFromSuperview() }
            for space in snapshot.spaces {
                let button = SpaceDockButton(title: "", target: self, action: #selector(dockClicked(_:)))
                button.spaceID = space.id
                button.isBordered = false
                button.menuProvider = { [weak self] in self?.spaceMenu(spaceID: space.id) }
                dock.addSubview(button)
            }
        }
        if !privateWindow {
            for (index, space) in snapshot.spaces.enumerated() {
                let button = dock.subviews[index] as! SpaceDockButton
                button.setGlyph(space.icon ?? String(space.title.prefix(1)), bold: index == spaceIndex)
                button.tag = index
                button.toolTip = space.title
                button.setAccessibilityLabel(space.title)
                button.setAccessibilityHelp(space.title)
            }
            dock.selectedIndex = spaceIndex
            updateDockSelection()
            dock.layoutSubtreeIfNeeded()
        }
    }

    private func reloadFavorites() {
        traceSpaceWheelMotion("favorites-rebuild")
        if privateWindow {
            favoritesHeight.constant = 0
            spaceColumn.setCustomSpacing(0, after: favorites)
            for id in Array(favoriteTiles.keys) { favoriteTiles.removeValue(forKey: id)?.removeFromSuperview() }
            favorites.arrangedSubviews.forEach { $0.removeFromSuperview() }
            return
        }
        var models: [Row?] = (snapshotSpace?.favorites ?? []).map { $0 }
        if let index = dragFavoriteIndex, let drag {
            models.removeAll { $0?.id == drag.row.id }
            models.insert(nil, at: min(index, models.count))
        }
        let ids = Set(models.compactMap { $0?.id })
        let focused = window?.firstResponder as? FavoriteTile
        for id in Array(favoriteTiles.keys) where !ids.contains(id) {
            favoriteTiles.removeValue(forKey: id)?.removeFromSuperview()
        }
        let columns = SidebarDragMetrics.favoriteColumns(sidebarWidth: bounds.width)
        let lineCount = (models.count + columns - 1) / columns
        favoritesHeight.constant = CGFloat(lineCount * 47 + max(0, lineCount - 1) * 8)
        spaceColumn.setCustomSpacing(models.isEmpty ? 0 : 22, after: favorites)
        var lines = favorites.arrangedSubviews.compactMap { $0 as? NSStackView }
        while lines.count < lineCount {
            let line = NSStackView()
            line.distribution = .fillEqually
            line.spacing = 8
            favorites.addArrangedSubview(line)
            NSLayoutConstraint.activate([
                line.heightAnchor.constraint(equalToConstant: 47),
                line.widthAnchor.constraint(equalTo: favorites.widthAnchor),
            ])
            lines.append(line)
        }
        for index in 0..<lineCount {
            let line = lines[index]
            line.arrangedSubviews.filter { !($0 is FavoriteTile) }.forEach { $0.removeFromSuperview() }
            let start = index * columns
            var tiles: [NSView] = models[start..<min(start + columns, models.count)].map { row in
                guard let row else { return NSView() }
                let tile: FavoriteTile
                if let existing = favoriteTiles[row.id] {
                    tile = existing
                    if tile.row != row { tile.update(row: row, iconText: row.url.flatMap(favoriteIconText)) }
                } else {
                    tile = FavoriteTile(row: row, iconText: row.url.flatMap(favoriteIconText)) { [weak self] row in self?.select(row) }
                    favoriteTiles[row.id] = tile
                    tile.accent = spaceAccent
                    applyFavoriteStatus(tile)
                    wireDrag(tile)
                    tile.menuProvider = { [weak self, weak tile] in
                        guard let self, !self.isScrollPreview, let tile else { return nil }
                        return self.favoriteMenu(row: tile.row)
                    }
                }
                tile.refusesFirstResponder = isScrollPreview
                return tile
            }
            while tiles.count < columns { tiles.append(NSView()) }
            arrange(tiles, in: line)
        }
        lines.dropFirst(lineCount).forEach { $0.removeFromSuperview() }
        if let focused, favoriteTiles[focused.row.id] === focused, window?.firstResponder !== focused {
            window?.makeFirstResponder(focused)
        }
        tooltip.capture(in: favorites)
    }

    private func rowView(for row: Row, pinned: Bool) -> SidebarRowView {
        let view: SidebarRowView
        let selected = row.id == selectedID
        let existing = rowViews[row.id]
        if let existing {
            view = existing
        } else {
            view = SidebarRowView(row: row, selected: selected) { [weak self] row in self?.select(row) }
            rowViews[row.id] = view
            rows.addArrangedSubview(view)
            view.widthAnchor.constraint(equalTo: rows.widthAnchor).isActive = true
            view.accent = spaceAccent
            view.hintClock = { [weak self] in self?.renameHintClock() ?? CACurrentMediaTime() }
            view.hintReduceMotion = { [weak self] in self?.dragReduceMotion() ?? true }
            wireDrag(view)
            view.menuProvider = { [weak self, weak view] pane in
                guard let self, let row = view?.row else { return nil }
                switch row.kind {
                case .folder: return self.folderMenu(row: row)
                case .split: return self.splitMenu(row: row, pane: pane)
                case .tab: return view?.pinned == true ? self.pinnedMenu(row: row) : self.todayMenu(row: row)
                case .noTabs: return nil
                }
            }
            view.onRename = { [weak self] row in self?.beginRename(id: row.id) }
            view.onKeyboardTraverse = { [weak self, weak view] backwards in
                guard let view else { return false }
                return self?.focusClippedRow(nextTo: view.row.id, backwards: backwards) == true
            }
            view.onRenameCommit = { [weak self] row, title, done in self?.commitRename(row: row, title: title, completion: done) }
            view.onRenameEnd = { [weak self] in
                guard let self, self.renamingID == row.id else { return }
                self.renamingID = nil
                if let index = self.rowLayout.rowIndices[row.id], self.renderedRange?.contains(index) == false {
                    self.removeRow(id: row.id)
                }
                self.notifyAutoArchiveReady()
            }
            view.onClose = { [weak self] id in
                guard let self, let target = self.closeTarget(for: id) else { return }
                // R1/D2: the button showed Close (a loaded pin’s −) or Archive; it passes that and the
                // id it showed, so a stale click cannot be upgraded in the queue.
                if target.action == .archive { self.onArchive?(target.id) } else { self.onClose?(target.id) }
            }
            view.onMute = { [weak self] id, muted in self?.onMute?(id, muted) }
        }
        let placementChanged = view.pinned != pinned || view.privateWindow != privateWindow
        if view.pinned != pinned { view.pinned = pinned }
        if view.privateWindow != privateWindow { view.privateWindow = privateWindow }
        view.closeCaps = closeCaps
        let changed = placementChanged || view.row != row || view.selected != selected
        if changed {
            view.update(row: row, selected: selected, placementChanged: placementChanged)
        }
        let panes = row.kind == .split ? paneRows(of: row.id) : []
        let rebuilt = view.updateSegments(panes, active: snapshot.selectedId, crashed: paintedRowPresentation.crashedItems)
        for pane in panes {
            splitOwners[pane.id] = row.id
            if rebuilt { applyPanePresentation(view, id: pane.id) }
        }
        applyPresentation(view)
        if existing == nil || changed || rebuilt { tooltip.capture(in: view) }
        view.acceptsKeyboardFocus = !isScrollPreview
        view.dragSource = drag?.active == true && drag?.row.id == row.id
        return view
    }

    // F3: the open, empty folder's line. It is not in rowViews: nothing selects, renames or
    // drags it; SidebarDrag resolves a drop on it into the folder it names.
    private func noTabsView(for row: Row) -> SidebarNoTabsRow {
        if let existing = noTabsRows[row.id], existing.row.parentId == row.parentId { return existing }
        noTabsRows.removeValue(forKey: row.id)?.removeFromSuperview()
        let view = SidebarNoTabsRow(row: row)
        view.translatesAutoresizingMaskIntoConstraints = false
        noTabsRows[row.id] = view
        return view
    }

    @discardableResult
    public func applyRowPresentation(_ update: (inout RowPresentation) -> Void) -> Set<String> {
        let before = paintedRowPresentation
        update(&rowPresentation)
        let after = rowPresentation
        paintedRowPresentation = after
        let icons = Set(before.favicons.keys).union(after.favicons.keys).filter { before.favicons[$0] !== after.favicons[$0] }
        var changed = before.crashedItems.symmetricDifference(after.crashedItems)
        changed.formUnion(before.unreadItems.symmetricDifference(after.unreadItems))
        changed.formUnion(icons)
        if before.rowStates != after.rowStates {
            let states = Set(before.rowStates.keys).union(after.rowStates.keys)
            changed.formUnion(states.filter { before.rowStates[$0] != after.rowStates[$0] })
        }
        if workCountsForCheck != nil, rowViews.count + favoriteTiles.count > 1,
           rowViews.keys.allSatisfy(changed.contains), favoriteTiles.keys.allSatisfy(changed.contains) {
            workCountsForCheck?.statusSweeps += 1
        }
        for id in changed {
            if let view = rowViews[id] { applyPresentation(view) }
            if let tile = favoriteTiles[id] { applyFavoriteStatus(tile) }
            if let owner = splitOwners[id], let view = rowViews[owner] { applyPanePresentation(view, id: id) }
        }
        if let copy = dragCopyView {
            if changed.contains(copy.row.id) { applyPresentation(copy) }
            for id in copy.paneIDs where changed.contains(id) { applyPanePresentation(copy, id: id) }
        }
        if !changed.isEmpty {
            for preview in scrollPreviews { preview.applyRowPresentation { $0 = after } }
        }
        return icons
    }

    private func applyPresentation(_ view: SidebarRowView) {
        let id = view.row.id
        let presentation = paintedRowPresentation
        view.updatePresentation(status: presentation.rowStates[id], favicon: presentation.favicons[id],
                                crashed: presentation.crashedItems.contains(id), unread: presentation.unreadItems.contains(id))
    }

    private func applyPanePresentation(_ view: SidebarRowView, id: String) {
        view.updatePanePresentation(id: id, favicon: paintedRowPresentation.favicons[id],
                                    crashed: paintedRowPresentation.crashedItems.contains(id))
    }

    private func applyFavoriteStatus(_ tile: FavoriteTile) {
        let id = tile.row.id
        let presentation = paintedRowPresentation
        tile.updateStatus(favicon: presentation.favicons[id], status: presentation.rowStates[id],
                          unread: presentation.unreadItems.contains(id))
    }

    // The row the core says is a folder's empty line is drawn by its own view, so the rows
    // stack needs that view instead of a SidebarRowView.
    private func listView(for row: Row, pinned: Bool) -> NSView {
        row.kind == .noTabs ? noTabsView(for: row) : rowView(for: row, pinned: pinned)
    }

    private func removeRow(id: String) {
        if let retired = retiringRows.removeValue(forKey: id) {
            retired.layer?.removeAnimation(forKey: "row.close.fade")
            retired.removeFromSuperview()
            return
        }
        guard let view = rowViews.removeValue(forKey: id) else { return }
        guard let fadeFrame, fadeFrame.id == id else { view.removeFromSuperview(); return }
        rows.removeArrangedSubview(view)
        view.removeFromSuperview()
        view.translatesAutoresizingMaskIntoConstraints = true
        addSubview(view)
        view.frame = fadeFrame.frame
        view.acceptsKeyboardFocus = false
        view.setAccessibilityHidden(true)
        retiringRows[id] = view
        CATransaction.begin()
        CATransaction.setCompletionBlock { [weak self, weak view] in
            Task { @MainActor in
                guard let self, let view, self.retiringRows[id] === view else { return }
                self.removeRow(id: id)
            }
        }
        let animation = CABasicAnimation(keyPath: "opacity")
        animation.fromValue = 1
        animation.toValue = 0
        animation.duration = SidebarMetrics.rowCloseFadeDuration
        animation.timingFunction = SidebarMetrics.easeOutCubic
        animation.fillMode = .forwards
        animation.isRemovedOnCompletion = false
        view.layer?.add(animation, forKey: "row.close.fade")
        CATransaction.commit()
    }

    private func arrange(_ views: [NSView], in stack: NSStackView) {
        guard stack.arrangedSubviews != views else { return }
        if stack === rows { workCountsForCheck?.rowOrderChanges += 1 }
        for (index, view) in views.enumerated() {
            if index >= stack.arrangedSubviews.count || stack.arrangedSubviews[index] !== view {
                stack.insertArrangedSubview(view, at: index)
            }
        }
    }

    private func select(_ row: Row) {
        if row.kind == .noTabs { return }
        if row.kind == .folder {
            performEdit(.collapse(id: row.id, collapsed: !row.collapsed))
            return
        }
        let previous = renderContext
        snapshot.selectedId = row.id
        selectedID = Self.sidebarSelection(snapshot)
        renderSidebar(previous: previous)
        revealSelection()
        onSelect?(row)
    }

    // Why not close a member: the split is one row and ⌘W closes the split in the adapter.
    public enum RowCloseAction { case close, archive }

    public func closeTarget(for id: String) -> (id: String, action: RowCloseAction)? {
        guard let space = snapshotSpace,
              let row = (space.today + space.pinned + space.favorites).first(where: { $0.id == id }) else { return nil }
        return (id, !privateWindow && rowCloseArchives(row, in: space) ? .archive : .close)
    }

    public func revealSelection(animated: Bool = true) {
        guard let id = selectedID, let frame = listRowFrame(id) else { return }
        layoutSubtreeIfNeeded()
        listScroll.reveal(frame, animated: animated)
    }

    @objc private func dockClicked(_ sender: NSButton) {
        setLibraryOpen(false)
        setCreateSpaceOpen(false)
        showSpace(at: sender.tag)
    }

    override public func scrollWheel(with event: NSEvent) {
        if !handleSpaceScroll(event) { super.scrollWheel(with: event) }
    }
    override public func hitTest(_ point: NSPoint) -> NSView? {
        guard !isScrollPreview, let hit = super.hitTest(point) else { return nil }
        // A faded column part lies under the Library page while it slides, so it must not take the press.
        if libraryOpenFraction > 0, isLibraryFadedColumnPart(hit) { return nil }
        return isWindowDragArea(hit) ? self : hit
    }

    /// The stack column's parts that stay put when a page slides: the Library page passes over them.
    var libraryFadedColumnParts: [NSView] { [urlField, actionsRow, historyBanner, mediaCard, bottomBar] }

    private func isLibraryFadedColumnPart(_ hit: NSView) -> Bool {
        var view: NSView? = hit
        while let current = view, current !== self {
            if libraryFadedColumnParts.contains(where: { $0 === current }) { return true }
            view = current.superview
        }
        return false
    }

    /// The sidebar's empty areas (P4, the owner's hands-on session 2026-11-15): a press there
    /// moves the window as a title bar does. The row list's own empty area belongs to
    /// `SidebarScrollView`, so a wheel below the last row still scrolls the rows.
    func isWindowDragArea(_ hit: NSView) -> Bool {
        hit === mainColumn || hit === spaceViewport || hit === spaceColumn || hit === favorites
            || hit === actionsRow || hit === mediaCard || hit === bottomBar || hit === dock
    }

    /// The press this view's drag area stored, from its `mouseDown` to its release.
    private var windowDrag: WindowDrag.Held?

    override public func mouseDown(with event: NSEvent) {
        windowDrag = WindowDrag.Held(in: self, with: event)
    }

    override public func mouseDragged(with event: NSEvent) {
        windowDrag?.dragged(to: WindowDrag.screenPoint(of: event, in: self))
    }

    override public func mouseUp(with event: NSEvent) {
        windowDrag?.released(at: WindowDrag.screenPoint(of: event, in: self))
        windowDrag = nil
    }

    /// The press that activates a background window drags it too, as a title bar's does; only
    /// this view's own hit (a drag area, see `hitTest`) reaches here.
    override public func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    // AppKit's title-strip drag must not run beside WindowDrag's stored-press drag.
    override public var mouseDownCanMoveWindow: Bool { false }

    override public func accessibilityChildren() -> [Any]? {
        isScrollPreview ? [] : super.accessibilityChildren()
    }

    private func handleSpaceScroll(_ event: NSEvent, from source: NSScrollView? = nil) -> Bool {
        if wheelMotionTrace != nil {
            traceSpaceWheelMotion("wheel-received", detail: "t=\(event.timestamp) dx=\(event.scrollingDeltaX) dy=\(event.scrollingDeltaY)")
        }
        let decision = decideSpaceScroll(event, from: source)
        traceSpaceWheelMotion("wheel-action", detail: decision.action)
        SpaceScrollTrace.write(event, action: decision.action)
        return decision.handled
    }

    /// The scroll classifier's answer for one event and the name the trace prints for it. Split
    /// out of `handleSpaceScroll` so the trace sees every decision, including the ones that hand
    /// the event back to AppKit.
    func decideSpaceScroll(_ event: NSEvent, from source: NSScrollView? = nil) -> (handled: Bool, action: String) {
        guard !isScrollPreview else { return (false, "preview") }
        defer {
            if !event.momentumPhase.isEmpty {
                if event.momentumPhase.contains(.ended) || event.momentumPhase.contains(.cancelled) {
                    cancelMomentumQuiet()
                    notifyAutoArchiveReady()
                } else {
                    cancelMomentumQuiet()
                }
            } else if event.phase.contains(.ended) {
                armMomentumQuiet()
            } else if event.phase.contains(.cancelled) {
                cancelMomentumQuiet()
                notifyAutoArchiveReady()
            } else {
                cancelMomentumQuiet()
            }
        }
        lastScrollEventAt = pullClock()
        if !event.momentumPhase.isEmpty {
            scrollGestureActive = !event.momentumPhase.contains(.ended) && !event.momentumPhase.contains(.cancelled)
        } else if !event.phase.isEmpty {
            scrollGestureActive = !event.phase.contains(.ended) && !event.phase.contains(.cancelled)
        }
        gestureExpiryTimer?.invalidate()
        gestureExpiryTimer = nil
        if scrollGestureActive {
            let timer = Timer(timeInterval: 2, repeats: false) { [weak self] _ in
                MainActor.assumeIsolated { self?.stepGestureExpiry() }
            }
            gestureExpiryTimer = timer
            RunLoop.main.add(timer, forMode: .common)
        }
        layoutSubtreeIfNeeded()
        let phase: SpaceScrollEvent.Phase
        if event.phase.contains(.began) { phase = .began }
        else if event.phase.contains(.ended) { phase = .ended }
        else if event.phase.contains(.cancelled) { phase = .cancelled }
        else if event.phase.contains(.mayBegin) { phase = .mayBegin }
        else if event.phase.isEmpty { phase = .none }
        else { phase = .changed }
        let input = SpaceScrollEvent(dx: event.scrollingDeltaX, dy: event.scrollingDeltaY, phase: phase,
                                     momentum: !event.momentumPhase.isEmpty,
                                     inverted: event.isDirectionInvertedFromDevice, time: event.timestamp)
        if input.kind == .wheel && wheelPullPlaying && abs(input.dx) > abs(input.dy) {
            let delta = input.dx * (input.inverted ? -1 : 1) * (spaceScrollDirection == .reversed ? -1 : 1)
            if delta < 0 { return (true, "wheel-pull-playing") }
        }
        let origin: ScrollOrigin = libraryOpen ? (library.isOverRail(event) ? .rail : .list) : .page
        if phase == .began {
            scrollOrigin = origin
            scrollAxis = nil
            gestureScroll = source
        }
        let owner = input.kind == .wheel ? origin : (scrollOrigin ?? origin)
        let axis: ScrollAxis?
        if input.kind == .wheel {
            axis = abs(input.dx) > abs(input.dy) ? .horizontal : .vertical
        } else {
            if scrollAxis == nil && (input.dx != 0 || input.dy != 0) {
                scrollAxis = abs(input.dx) > abs(input.dy) ? .horizontal : .vertical
            }
            axis = scrollAxis
        }
        if (drag != nil || dragSettling) && axis != .vertical { return (true, "row-drag") }
        if owner == .list || axis == .vertical {
            if axis == .horizontal { return (true, "list-horizontal") }
            if input.kind == .trackpad, let scroll = gestureScroll, scroll !== source {
                scroll.scrollWheel(with: event)
                return (true, "forwarded-to-gesture-view")
            }
            return (false, "vertical")
        }
        let layer = libraryOpen ? library.layer : createSpaceOpen ? creation.layer : spaceColumn.layer
        let offset = layer?.animation(forKey: "space.scroll") == nil
            ? layer?.transform.m41 : (layer?.presentation()?.transform.m41 ?? layer?.transform.m41)
        let logicalIndex = scrollPageIndex
        let action = spaceScroll.handle(input, index: logicalIndex, count: snapshot.spaces.count,
                                        pitch: spacePagePitch, presentationOffset: Double(offset ?? 0),
                                        direction: spaceScrollDirection, wheelPausedUntil: &wheelPausedUntil)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        var diagnosesCommit = false
        defer { commitSpaceScrollTransaction(diagnosesSpring: diagnosesCommit) }
        switch action {
        case .vertical: return (false, "vertical")
        case .ignored: return (true, "ignored")
        case .pull:
            if wheelMotionTrace != nil {
                beginWheelMotionTrace("pull")
                traceSpaceWheelMotion("wheel-received", detail: "t=\(event.timestamp) dx=\(event.scrollingDeltaX) dy=\(event.scrollingDeltaY)")
            }
            playWheelPull(from: Double(offset ?? 0))
            return (true, "pull")
        case .follow(let followed):
            stopLookSampling()
            listScroll.stopReveal()
            stopPullAnimation()
            scrollGeneration += 1
            for (view, _) in scrollPages { removeSpaceScrollAnimation(view) }
            prepareScrollPages(offset: followed, following: true)
            updateDockSelection(offset: followed, sampling: true)
            for (view, origin) in scrollPages {
                let translation = origin + followed
                view.layer?.transform = CATransform3DMakeTranslation(translation, 0, 0)
                if view.superview === spaceViewport && view !== spaceColumn {
                    // Why hold the presentation value: AppKit can reset the model transform while attaching a page.
                    let hold = CABasicAnimation(keyPath: "transform.translation.x")
                    hold.fromValue = translation
                    hold.toValue = translation
                    hold.fillMode = .both
                    hold.isRemovedOnCompletion = false
                    view.layer?.add(hold, forKey: "space.scroll")
                }
            }
            pullIndicator.update(excess: spaceScroll.followedExcess)
            return (true, String(format: "follow %.1f", followed))
        case .settle(let index, let offset, let switched):
            if wheelMotionTrace != nil {
                beginWheelMotionTrace("settle \(logicalIndex)->\(index) event=\(event.timestamp) dx=\(event.scrollingDeltaX) dy=\(event.scrollingDeltaY)")
                traceSpaceWheelMotion("wheel-received", detail: "t=\(event.timestamp) dx=\(event.scrollingDeltaX) dy=\(event.scrollingDeltaY)")
            }
            stopPullAnimation()
            if index == snapshot.spaces.count && switched {
                openCreationAfterPull()
                return (true, "pull-create")
            }
            let excess = pullIndicator.excess
            let from = offset + Double(index - logicalIndex) * spacePagePitch
            let previousSpace = spaceIndex
            if switched {
                if index == -1 { setLibraryOpen(true, scrolling: true) }
                else { setLibraryOpen(false, scrolling: true); setCreateSpaceOpen(false, scrolling: true); scrollToSpace(at: index) }
            }
            prepareScrollPages(offset: from, departingIndex: logicalIndex)
            diagnosesCommit = input.kind == .wheel && SpaceWheelMotionTrace.diagnosesLayers
            settleScroll(from: from, switched: switched, wheel: input.kind == .wheel)
            if spaceIndex != previousSpace, lookSampling != nil, from != 0, !spaceReduceMotion() {
                spaceTitleWait = .movement(from: from)
            }
            if excess > 0 { returnPullIndicator(excess: excess) }
            return (true, "settle \(logicalIndex)->\(index)\(switched ? " switched" : "")")
        }
    }

    private func commitSpaceScrollTransaction(diagnosesSpring: Bool) {
        let trace = diagnosesSpring ? wheelMotionTrace : nil
        if let trace {
            trace.transaction(stage: "before-submit", layer: pageView.layer, hostTime: CACurrentMediaTime(),
                              disableActions: CATransaction.disableActions())
        }
        CATransaction.commit()
        if let trace {
            trace.submitOutermost = SpaceWheelMotionTrace.isOutermostAfterCommit()
            trace.transaction(stage: "after-submit", layer: pageView.layer, hostTime: CACurrentMediaTime(),
                              disableActions: CATransaction.disableActions())
            if let layer = pageView.layer, let origin = scrollPages.first(where: { $0.0 === pageView })?.1 {
                trace.observeOnset(layer: layer, origin: origin)
            }
            let number = trace.switches
            DispatchQueue.main.async { [weak trace] in
                guard let trace, trace.switches == number else { return }
                trace.mark("main-queue-after-submit")
            }
        }
    }

    public func traceSpaceWheelMotion(_ name: String, detail: String = "") {
        wheelMotionTrace?.mark(name, detail: detail)
    }

    private func beginWheelMotionTrace(_ detail: String) {
        guard let trace = wheelMotionTrace else { return }
        trace.begin(detail)
        sampleWheelMotion(source: "before-switch")
        let switchNumber = trace.switches
        trace.schedule(2) { [weak trace] in
            guard let trace, trace.switches == switchNumber else { return }
            trace.finish("trace-deadline")
        }
        startWheelMotionSampling()
    }

    private func startWheelMotionSampling() {
        guard SpaceWheelMotionTrace.samplesMotion, window != nil,
              let trace = wheelMotionTrace, trace.displayLink == nil else { return }
        trace.displayLink = displayLink(target: self, selector: #selector(sampleWheelMotionDisplay(_:)))
        trace.displayLink?.add(to: .main, forMode: .common)
        if SpaceWheelMotionTrace.diagnosesLayers, let screen = window?.screen {
            trace.onsetProbe = WheelOnsetProbe(screen: screen)
        }
    }

    @objc private func sampleWheelMotionDisplay(_ link: CADisplayLink) {
        sampleWheelMotion(source: "display-link", displayLink: link)
    }

    private func sampleWheelMotion(source: String, displayLink: CADisplayLink? = nil) {
        guard SpaceWheelMotionTrace.samplesMotion, let trace = wheelMotionTrace, trace.start != nil else { return }
        let work = SpaceWheelWork()
        defer { work?.end(source) }
        var probe: (layer: CALayer?, presentation: CALayer?, time: CFTimeInterval)?
        let activeView = pageView
        let pages: [[String: Any]] = scrollPages.enumerated().map { index, page in
            let (view, origin) = page
            let layer = view.layer
            let active = view === activeView
            let readTime = active && displayLink != nil && SpaceWheelMotionTrace.diagnosesLayers ? CACurrentMediaTime() : nil
            let presentation = layer?.presentation()
            if let readTime { probe = (layer, presentation, readTime) }
            let name = index == 0 ? "space-column" : index == 1 ? "library" : index == 2 ? "creation" : "preview"
            return ["page": name, "id": ObjectIdentifier(view).debugDescription, "origin": origin,
                    "model": Double(layer?.transform.m41 ?? 0),
                    "offset": presentation.map { Double($0.transform.m41) } as Any? ?? NSNull(),
                    "animation": layer?.animation(forKey: "space.scroll") != nil,
                    "has_presentation": presentation != nil, "layer_attached": layer?.superlayer != nil,
                    "active": active, "hidden": view.isHidden]
        }
        let sampleTime = probe == nil ? nil : CACurrentMediaTime()
        let layerRead = probe.map { SpaceWheelMotionTrace.layerRead($0.layer, presentation: $0.presentation, at: $0.time) }
        trace.sample(pages, source: source, displayLink: displayLink, layerRead: layerRead, at: sampleTime)
    }

    private func removeSpaceScrollAnimation(_ view: NSView) {
        traceSpaceWheelMotion("removeAnimation", detail: ObjectIdentifier(view).debugDescription)
        sampleWheelMotion(source: "before-remove")
        view.layer?.removeAnimation(forKey: "space.scroll")
    }

    // Why a timer sample as well: VM displays may never deliver display-link callbacks.
    public func checkSampleSpaceWheelMotion() {
        guard CommandLine.arguments.contains("--ararat-screen=space-wheel-motion") else { return }
        startWheelMotionSampling()
        sampleWheelMotion(source: "check-timer")
    }

    public func checkFinishSpaceWheelMotion() {
        guard CommandLine.arguments.contains("--ararat-screen=space-wheel-motion") else { return }
        wheelMotionTrace?.finish("check-complete")
        wheelMotionTrace?.stopSampling()
    }

    public var checkSpaceWheelMotionCounts: [String: Int] {
        guard CommandLine.arguments.contains("--ararat-screen=space-wheel-motion"), let trace = wheelMotionTrace else { return [:] }
        return trace.sampleCounts.merging(["switches": trace.switches]) { _, new in new }
    }

    public var checkSpaceWheelDrawnRect: NSRect {
        guard let row = wheelDrawnRow else { return .zero }
        row.frame = NSRect(x: 0, y: spaceColumn.bounds.midY, width: spaceColumn.bounds.width, height: 4)
        return row.convert(row.bounds, to: nil)
    }

    public var checkSpaceWheelDrawnDiagnostics: [String: Any] {
        guard let row = wheelDrawnRow else { return ["installed": false] }
        func rect(_ value: CGRect) -> [String: Double] {
            ["x": value.minX, "y": value.minY, "width": value.width, "height": value.height]
        }
        return ["installed": true, "space_index": spaceIndex, "pattern_space": row.space,
                "window_attached": row.window != nil, "hidden": row.isHiddenOrHasHiddenAncestor,
                "window_visible": row.window?.isVisible ?? false,
                "window_occlusion_visible": row.window?.occlusionState.contains(.visible) ?? false,
                "alpha": row.alphaValue, "layer_opacity": row.layer?.opacity ?? 1,
                "frame_in_column": rect(row.frame), "bounds": rect(row.bounds), "visible_rect": rect(row.visibleRect),
                "window_rect": rect(row.convert(row.bounds, to: nil)), "column_bounds": rect(spaceColumn.bounds),
                "viewport_window_rect": rect(spaceViewport.convert(spaceViewport.bounds, to: nil)),
                "layer_attached": row.layer?.superlayer != nil, "has_presentation": row.layer?.presentation() != nil,
                "draw_count": row.drawCount, "last_drawn_space": row.lastDrawnSpace as Any? ?? NSNull()]
    }

    public var checkSpaceWheelMotionResult: (conditions: [String: Bool], inconclusive: Set<String>) {
        guard CommandLine.arguments.contains("--ararat-screen=space-wheel-motion"), let trace = wheelMotionTrace else {
            return ([:], [])
        }
        return (trace.conditions, trace.inconclusive)
    }

    private var libraryPageOrigin: Double { Double(-1 - scrollPageIndex) * spacePagePitch }

    private var scrollPages: [(NSView, Double)] {
        [(spaceColumn, Double(spaceIndex - scrollPageIndex) * spacePagePitch), (library, libraryPageOrigin),
         (creation, Double(snapshot.spaces.count - scrollPageIndex) * spacePagePitch)] + scrollPreviews.compactMap { preview in
            preview.superview.map { ($0, Double(preview.spaceIndex - scrollPageIndex) * spacePagePitch - $0.frame.minX) }
        }
    }

    private func scrollToSpace(at index: Int) {
        let decision = spaceScroll
        showSpace(at: index, animatedReveal: false)
        spaceScroll = decision
    }

    private func deferScrollSnapshot(_ apply: @escaping (SidebarView) -> Void) -> Bool {
        guard showingScrollPages || scrollSnapshotDrainScheduled else { return false }
        let work = SpaceWheelWork()
        defer { work?.end("snapshot-deferred") }
        // Why not keep only the latest: creation, restore and close replies also carry UI side effects.
        deferredScrollSnapshots.append(apply)
        traceSpaceWheelMotion("snapshot-deferred")
        return true
    }

    private func drainScrollSnapshots() {
        let work = SpaceWheelWork()
        defer { work?.end("snapshot-drain") }
        scrollSnapshotDrainScheduled = false
        let applies = deferredScrollSnapshots
        deferredScrollSnapshots.removeAll()
        for apply in applies { apply(self) }
    }

    public var scrollPreviewsReady: ((String) -> Bool)?

    public func scheduleScrollPrebuild() {
        guard !isScrollPreview, !scrollPrebuildScheduled else { return }
        scrollPrebuildScheduled = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.scrollPrebuildScheduled = false
            if self.prebuildScrollPages() { self.scheduleScrollPrebuild() }
        }
    }

    @discardableResult
    func prebuildScrollPages() -> Bool {
        let work = SpaceWheelWork()
        defer { work?.end("prebuild") }
        guard !isScrollPreview, window?.inLiveResize == false, canPublishAutoArchive, pullStep == nil,
              !spaceViewport.bounds.isEmpty, let spaceID = snapshotSpace?.id,
              scrollPreviewsReady?(spaceID) != false else { return false }
        let indices = [scrollPageIndex - 1, scrollPageIndex + 1].filter {
            snapshot.spaces.indices.contains($0) && $0 != spaceIndex
        }
        let reachable = Set(indices.map { snapshot.spaces[$0].id })
        removeScrollPreviews(except: Set(indices))
        preparedScrollPreviews = preparedScrollPreviews.filter { reachable.contains($0.key) }
        var prepared = false
        let frame = spaceViewport.convert(bounds, from: self)
        for index in indices {
            let space = snapshot.spaces[index]
            let focused = previewFocus(in: space)
            let attached = scrollPreviews.first { $0.spaceIndex == index }
            guard attached?.snapshotSpace != space || attached?.snapshot.selectedId != focused ||
                    attached?.frame != frame || attached?.newTabRowShown != newTabRowShown ||
                    attached?.superview?.bounds.size != spaceViewport.bounds.size else { continue }
            if prepared { return true }
            prepared = true
            traceSpaceWheelMotion("idle-preview", detail: "index=\(index)")
            let preview = attached.map { scrollPreview($0, index: index, focused: focused, frame: frame) }
                ?? attachScrollPreview(at: index)
            preview.superview?.frame = scrollPreviewFrame(at: index)
            layoutScrollPreview(preview, reveal: true)
            preview.refreshRowColors()
            traceSpaceWheelMotion("idle-preview-end", detail: "index=\(index)")
        }
        return false
    }

    private func previewFocus(in space: SpaceSnapshot) -> String? {
        guard let id = snapshot.selectedId else { return nil }
        return (space.favorites + space.pinned + space.today).contains { $0.id == id } ? id : nil
    }

    private func scrollPreview(_ cached: SidebarView?, index: Int, focused: String?, frame: NSRect) -> SidebarView {
        let space = snapshot.spaces[index]
        var pageSnapshot = snapshot
        pageSnapshot.shownSpaceId = space.id
        pageSnapshot.selectedId = focused
        let preview: SidebarView
        if let cached {
            preview = cached
            let previous = preview.renderContext
            preview.snapshot = pageSnapshot
            preview.spaceIndex = index
            preview.selectedID = focused == nil ? nil : selectedID
            preview.focusedPane = focused == nil ? nil : focusedPane
            if previous.space != space || previous.snapshot.selectedId != focused || previous.selection != preview.selectedID {
                traceSpaceWheelMotion("preview-refresh", detail: "index=\(index)")
                preview.renderSidebar(previous: previous)
            }
        } else {
            preview = SidebarView(snapshot: pageSnapshot, favoriteIconText: favoriteIconText, previewIndex: index)
            preview.focusedPane = focused == nil ? nil : focusedPane
        }
        preview.updateURLField(URLFieldContent(url: preview.selectedURL, hasTab: preview.selectedID != nil), force: false)
        preview.newTabRowShown = newTabRowShown
        preview.frame = frame
        preview.applyRowPresentation { $0 = rowPresentation }
        return preview
    }

    private func prepareScrollPages(offset: Double, departingIndex: Int? = nil, following: Bool = false) {
        let work = SpaceWheelWork()
        defer { work?.end("prepare") }
        traceSpaceWheelMotion("prepareScrollPages")
        defer { traceSpaceWheelMotion("prepareScrollPages-end") }
        guard !spaceViewport.bounds.isEmpty, spacePagePitch > 0 else {
            if following { refreshLook(offset: offset, sampling: true) }
            return
        }
        let libraryX = libraryPageOrigin + offset
        if !libraryOpen && libraryX > -spacePagePitch && libraryX < spacePagePitch {
            if library.isHidden || library.superview == nil { libraryLookSpaceID = snapshotSpace?.id }
            if library.superview == nil { addSubview(library, positioned: .below, relativeTo: libraryButton); library.frame = bounds }
            library.isHidden = false
            updateLibrary()
        }
        if (libraryOpen && offset < 0) || (createSpaceOpen && offset > 0) { mainColumn.isHidden = noSpaceArchive != nil }
        showingScrollPages = true
        let position = Double(scrollPageIndex) - offset / spacePagePitch
        let visible = Int(floor(position))...Int(ceil(position))
        let neighbours = (scrollPageIndex - 1)...(scrollPageIndex + 1)
        removeScrollPreviews(except: Set(visible).union(neighbours))
        if following { refreshLook(offset: offset, sampling: true) }
        for index in visible where snapshot.spaces.indices.contains(index) && index != spaceIndex {
            guard !scrollPreviews.contains(where: { $0.spaceIndex == index }) else { continue }
            let preview = attachScrollPreview(at: index)
            layoutScrollPreview(preview, reveal: index != departingIndex)
            if following { preview.refreshRowColors() }
        }
    }

    private func scrollPreviewFrame(at index: Int) -> NSRect {
        spaceViewport.bounds.offsetBy(dx: Double(index - scrollPageIndex) * spacePagePitch, dy: 0)
    }

    private func attachScrollPreview(at index: Int) -> SidebarView {
        let work = SpaceWheelWork()
        defer { work?.end("attach") }
        traceSpaceWheelMotion("preview-row-rebuild", detail: "index=\(index)")
        let space = snapshot.spaces[index]
        let prepared = preparedScrollPreviews.removeValue(forKey: space.id)
        traceSpaceWheelMotion("preview-source", detail: prepared == nil ? "cold" : "prepared")
        let preview = scrollPreview(prepared, index: index, focused: previewFocus(in: space),
                                    frame: spaceViewport.convert(bounds, from: self))
        if workCountsForCheck != nil { preview.workCountsForCheck = .init() }
        preview.wantsLayer = true
        preview.setAccessibilityHidden(true)
        // Why not park with a layer transform: AppKit can resynchronize the backing layer to the view's frame.
        let page = NSView(frame: scrollPreviewFrame(at: index))
        page.wantsLayer = true
        page.layer?.masksToBounds = true
        page.setAccessibilityHidden(true)
        page.addSubview(preview)
        if let row = wheelDrawnRow {
            let marker = SpaceWheelDrawnRow(frame: row.convert(row.bounds, to: spaceViewport))
            marker.space = index
            page.addSubview(marker)
        }
        spaceViewport.addSubview(page, positioned: .below, relativeTo: spaceColumn)
        scrollPreviews.append(preview)
        return preview
    }

    private func layoutScrollPreview(_ preview: SidebarView, reveal: Bool) {
        let work = SpaceWheelWork()
        defer { work?.end("preview-layout") }
        preview.layoutSubtreeIfNeeded()
        if let id = preview.snapshotSpace?.id { preview.listScroll.move(to: spaceListOrigins[id] ?? 0) }
        if reveal { preview.revealSelection(animated: false) }
        var descendants = preview.subviews
        while let view = descendants.popLast() {
            (view as? NSControl)?.refusesFirstResponder = true
            (view as? SidebarRowView)?.acceptsKeyboardFocus = false
            descendants.append(contentsOf: view.subviews)
        }
        traceSpaceWheelMotion("preview-ready", detail: "index=\(preview.spaceIndex)")
    }

    func refreshLook(offset: Double = 0, sampling: Bool = false) {
        let work = SpaceWheelWork()
        defer { work?.end("refresh-look") }
        traceSpaceWheelMotion("refreshLook")
        defer { traceSpaceWheelMotion("refreshLook-end") }
        let accent = SpaceAccent.resolve(snapshotSpace?.look, privateWindow: privateWindow)
        if accent != spaceAccent {
            spaceAccent = accent
            urlField.accent = accent
            copyLinkButton.accent = accent
            siteControlsButton.accent = accent
            translationButton.accent = accent
            passwordOfferButton.accent = accent
            pullIndicator.accent = accent
            libraryButton.accent = accent
            for row in rowViews.values { row.accent = accent }
            for tile in favoriteTiles.values { tile.accent = accent }
            onSpaceAccentChanged?(accent)
        }
        guard let onLookChanged else { return }
        // U26f: a private window is always dark, whatever its space's look (it has none).
        if privateWindow {
            onLookChanged(Self.privateLook, Self.privateLook, 0, sampling)
            return
        }
        let position = Double(scrollPageIndex) - (spacePagePitch > 0 ? offset / spacePagePitch : 0)
        let lower = Int(floor(position))
        func look(at index: Int) -> Look? {
            if snapshot.spaces.indices.contains(index) { return snapshot.spaces[index].look }
            let id = index < 0 ? libraryLookSpaceID : creationLookSpaceID
            return (snapshot.spaces.first { $0.id == id } ?? snapshotSpace)?.look
        }
        let fraction = position - Double(lower)
        onLookChanged(look(at: lower), look(at: fraction == 0 ? lower : lower + 1), fraction, sampling)
    }

    func updateDockSelection(offset: Double = 0, sampling: Bool = false) {
        let position = CGFloat(scrollPageIndex) - (spacePagePitch > 0 ? CGFloat(offset / spacePagePitch) : 0)
        dock.updateSelection(at: position, sampling: sampling)
        let fraction = max(0, 1 - abs(position + 1))
        if sampling, fraction == 0, libraryOpenFraction == 0 { return }
        libraryOpenFraction = fraction
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        // The Library page slides over the column's fixed parts; they fade out with it, because the
        // Library draws no background of its own (LibraryView.updateFill) and would otherwise show
        // the URL field, the dock and the actions through its list.
        let columnAlpha = 1 - fraction
        for view in libraryFadedColumnParts where view.alphaValue != columnAlpha { view.alphaValue = columnAlpha }
        effectiveAppearance.performAsCurrentDrawingAppearance {
            let look = libraryLookSpaceID.flatMap { id in snapshot.spaces.first { $0.id == id } } ?? snapshotSpace
            libraryButton.libraryFill.backgroundColor = SpaceAccent.resolve(look?.look, privateWindow: privateWindow)
                .withAlphaComponent(SpaceDockButton.fillAlpha(fraction: fraction, appearance: effectiveAppearance)).cgColor
        }
        libraryButton.refreshAccent()
        refreshBottomGlyphs()
    }

    private func refreshBottomGlyphs() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            for (button, fill) in [(libraryButton as NSButton, libraryButton.libraryFill.backgroundColor), (plusButton, nil)] {
                guard let backdrop = SidebarPanelView.backdrop(behind: button, overlaidBy: fill) else { continue }
                let (color, opacity) = SpaceAccent.readableForeground(.labelColor, opacity: 1, on: backdrop, minimum: 3)
                button.contentTintColor = color == .labelColor ? nil : color.withAlphaComponent(opacity)
            }
        }
    }

    private var pageView: NSView { libraryOpen ? library : createSpaceOpen ? creation : spaceColumn }

    private var pagePresentationOffset: Double {
        Double(pageView.layer?.presentation()?.transform.m41 ?? pageView.layer?.transform.m41 ?? 0)
    }

    package func deferWindowTitle(_ refresh: @escaping () -> Void) -> Bool {
        guard spaceTitleWait != nil else { return false }
        if pendingTitleRefresh == nil { traceSpaceWheelMotion("title-deferred") }
        pendingTitleRefresh = refresh
        return true
    }

    private func releaseWindowTitle(_ reason: String) {
        spaceTitleWait = nil
        guard let refresh = pendingTitleRefresh else { return }
        pendingTitleRefresh = nil
        traceSpaceWheelMotion("title-refresh", detail: reason)
        refresh()
    }

    private func stopLookSampling() {
        lookSampling?.invalidate()
        lookSampling = nil
        releaseWindowTitle("stopped")
    }

    func sampleSpaceTitle(_ link: CADisplayLink, offset: CGFloat?, timestamp: Double, target: Double) {
        guard link === lookSampling else { return }
        switch spaceTitleWait {
        case .movement(let from):
            if let offset, offset != from { spaceTitleWait = .display(target: target) }
        case .display(let deadline):
            if timestamp >= deadline { releaseWindowTitle("display-link") }
        case nil: break
        }
    }

    @objc private func sampleLook(_ link: CADisplayLink) {
        guard link === lookSampling else { return }
        let layer = pageView.layer
        let offset = layer?.presentation()?.transform.m41
        sampleLook(offset: offset ?? layer?.transform.m41 ?? 0)
        sampleSpaceTitle(link, offset: offset, timestamp: link.timestamp, target: link.targetTimestamp)
    }

    private func sampleLook(offset: Double) {
        refreshLook(offset: offset, sampling: true)
        updateDockSelection(offset: offset, sampling: true)
    }

    @discardableResult
    func sampleLook() -> Double {
        let offset = pagePresentationOffset
        sampleLook(offset: offset)
        return offset
    }

    @discardableResult
    public func dockCheckSampleLook() -> Double {
        guard CommandLine.arguments.contains("--ararat-screen=dock") else { return 0 }
        return sampleLook()
    }

    // Check hook: the page slide's layer state, so an offset of 0 in the trace can be told apart —
    // no animation at all is a paging fault, an animation whose presentation stays 0 means this
    // display presents no frames.
    public var dockCheckScrollState: [String: Any] {
        guard CommandLine.arguments.contains("--ararat-screen=dock") else { return [:] }
        let layer = pageView.layer
        var state: [String: Any] = ["animation": layer?.animation(forKey: "space.scroll") != nil,
                                    "model": Double(layer?.transform.m41 ?? 0)]
        if let presentation = layer?.presentation() { state["presentation"] = Double(presentation.transform.m41) }
        return state
    }

    private func settleScroll(from offset: Double, switched: Bool, wheel: Bool = false) {
        traceSpaceWheelMotion("settleScroll", detail: "from=\(offset) to=0 switched=\(switched)")
        refreshLook(offset: offset)
        updateDockSelection(offset: offset)
        stopLookSampling()
        if window != nil {
            lookSampling = displayLink(target: self, selector: #selector(sampleLook(_:)))
            lookSampling?.add(to: .main, forMode: .common)
        }
        scrollGeneration += 1
        let response = switched ? SidebarMetrics.spaceSwitchResponse : SidebarMetrics.spaceReturnResponse
        let damping = switched ? SidebarMetrics.spaceSwitchDamping : SidebarMetrics.spaceReturnDamping
        let omega = 2 * CGFloat.pi / response
        let generation = scrollGeneration
        CATransaction.begin()
        CATransaction.setCompletionBlock { [weak self] in
            Task { @MainActor in
                guard let self, self.scrollGeneration == generation else { return }
                self.traceSpaceWheelMotion("spring-completed")
                self.finishScrollPresentation()
            }
        }
        let start = CACurrentMediaTime()
        for (index, (view, origin)) in scrollPages.enumerated() {
            guard let layer = view.layer else { continue }
            let spring = CASpringAnimation(keyPath: "transform.translation.x")
            spring.mass = 1
            spring.stiffness = omega * omega
            spring.damping = 2 * damping * omega
            spring.duration = spring.settlingDuration
            if wheel, index == 0 {
                wheelMotionTrace?.animationStarted(from: offset, response: response, damping: Double(damping),
                                                   duration: spring.duration,
                                                   scale: Double(window?.backingScaleFactor ?? 1), at: start)
            }
            spring.fillMode = .both
            spring.isRemovedOnCompletion = false
            spring.fromValue = origin + offset
            spring.toValue = origin
            // Why not use the default wheel start: Core Animation would start on its next update.
            if wheel { spring.beginTime = layer.convertTime(start, from: nil) }
            // Why not use the wheel's landing transform: a model read could jump ahead of the spring.
            layer.transform = CATransform3DMakeTranslation(origin + (wheel ? offset : 0), 0, 0)
            layer.add(spring, forKey: "space.scroll")
        }
        CATransaction.commit()
        traceSpaceWheelMotion("spring-committed")
        sampleWheelMotion(source: "animation-added")
    }

    func finishScrollPresentation() {
        traceSpaceWheelMotion("finishScrollPresentation")
        if let trace = wheelMotionTrace {
            let switchNumber = trace.switches
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak trace] in
                guard let trace, trace.switches == switchNumber else { return }
                trace.finish("presentation-finished")
            }
        }
        clearScrollPresentation()
        libraryDidLand()
        refreshPointer()
        notifyAutoArchiveReady()
    }

    private func clearScrollPresentation(drainSnapshots: Bool = true) {
        traceSpaceWheelMotion("clearScrollPresentation")
        stopLookSampling()
        refreshLook()
        updateDockSelection()
        stopPullAnimation()
        pullIndicator.update(excess: 0)
        scrollGeneration += 1
        for (view, _) in scrollPages {
            removeSpaceScrollAnimation(view)
            view.layer?.transform = CATransform3DIdentity
        }
        removeScrollPreviews(except: [])
        showingScrollPages = false
        library.isHidden = !libraryOpen
        if !libraryOpen { library.removeFromSuperview() }
        creation.isHidden = !createSpaceOpen
        if !createSpaceOpen { creation.removeFromSuperview() }
        creation.layer?.transform = CATransform3DIdentity
        mainColumn.isHidden = libraryOpen || createSpaceOpen || noSpaceArchive != nil
        library.layer?.transform = CATransform3DIdentity
        sampleWheelMotion(source: "after-clear")
        if drainSnapshots {
            drainScrollSnapshots()
        } else if !deferredScrollSnapshots.isEmpty && !scrollSnapshotDrainScheduled {
            scrollSnapshotDrainScheduled = true
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.scrollSnapshotDrainScheduled = false
                guard !self.showingScrollPages else { return }
                self.drainScrollSnapshots()
            }
        }
        scheduleScrollPrebuild()
    }

    private func removeScrollPreviews(except indices: Set<Int>) {
        for preview in scrollPreviews where !indices.contains(preview.spaceIndex) {
            if let id = preview.snapshotSpace?.id { preparedScrollPreviews[id] = preview }
            preview.superview?.removeFromSuperview()
            preview.removeFromSuperview()
        }
        scrollPreviews.removeAll { !indices.contains($0.spaceIndex) }
    }

    private func stopPullAnimation() {
        pullTimer?.invalidate()
        pullTimer = nil
        pullStep = nil
        wheelPullPlaying = false
    }

    private func animatePull(duration: Double, frame: @escaping @MainActor (Double) -> Void,
                             completion: @escaping @MainActor () -> Void) {
        stopPullAnimation()
        let start = pullClock()
        pullStep = { [weak self] in
            guard let self else { return }
            let elapsed = min(duration, self.pullClock() - start)
            frame(elapsed)
            if elapsed >= duration {
                self.stopPullAnimation()
                completion()
                self.notifyAutoArchiveReady()
            }
        }
        let timer = Timer(timeInterval: 1 / 120, repeats: true) { [weak self] timer in
            guard let self else { timer.invalidate(); return }
            MainActor.assumeIsolated { self.stepPull() }
        }
        pullTimer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    func stepPull() { pullStep?() }

    private func pullSpring(switched: Bool) -> CASpringAnimation {
        let spring = CASpringAnimation()
        let omega = 2 * Double.pi / (switched ? SidebarMetrics.spaceSwitchResponse : SidebarMetrics.spaceReturnResponse)
        spring.mass = 1
        spring.stiffness = omega * omega
        spring.damping = 2 * (switched ? SidebarMetrics.spaceSwitchDamping : SidebarMetrics.spaceReturnDamping) * omega
        return spring
    }

    private func springProgress(_ time: Double, spring: CASpringAnimation) -> Double {
        let omega = sqrt(spring.stiffness)
        let decay = spring.damping / 2
        let frequency = sqrt(omega * omega - decay * decay)
        return 1 - exp(-decay * time) * (cos(frequency * time) + decay / frequency * sin(frequency * time))
    }

    private func playWheelPull(from offset: Double) {
        stopLookSampling()
        let spring = pullSpring(switched: true)
        scrollGeneration += 1
        for (view, _) in scrollPages { removeSpaceScrollAnimation(view) }
        prepareScrollPages(offset: offset)
        for (view, origin) in scrollPages {
            view.layer?.transform = CATransform3DMakeTranslation(origin + offset, 0, 0)
        }
        animatePull(duration: spring.settlingDuration, frame: { [weak self] time in
            guard let self else { return }
            let raw = offset + (-SidebarMetrics.spaceCreateThreshold - offset) * self.springProgress(time, spring: spring)
            let followed = min(0, raw)
            let position = raw < 0 ? SpaceScrollState.rubberBand(raw) : raw
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            self.refreshLook(offset: position)
            for (view, origin) in self.scrollPages { view.layer?.transform = CATransform3DMakeTranslation(origin + position, 0, 0) }
            self.pullIndicator.update(excess: -followed)
            CATransaction.commit()
        }, completion: { [weak self] in
            self?.pullIndicator.update(excess: SidebarMetrics.spaceCreateThreshold)
            self?.openCreationAfterPull()
        })
        wheelPullPlaying = true
    }

    private func returnPullIndicator(excess: Double) {
        let spring = pullSpring(switched: false)
        let offset = abs(SpaceScrollState.rubberBand(excess))
        animatePull(duration: spring.settlingDuration, frame: { [weak self] time in
            guard let self else { return }
            let shown = max(0, offset * (1 - self.springProgress(time, spring: spring)))
            let raw = shown / (SidebarMetrics.spaceRubberCoefficient * (1 - shown / SidebarMetrics.spaceRubberDistance))
            self.pullIndicator.update(excess: raw)
        }, completion: { [weak self] in self?.pullIndicator.update(excess: 0) })
    }

    private func openCreationAfterPull() {
        let excess = max(SidebarMetrics.spaceCreateThreshold, pullIndicator.excess)
        clearScrollPresentation()
        setCreateSpaceOpen(true, scrolling: true)
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        pullIndicator.update(excess: excess)
        animatePull(duration: SidebarMetrics.spaceCreateExitDuration, frame: { [weak self] time in
            self?.pullIndicator.update(excess: excess, exit: 48 * time / SidebarMetrics.spaceCreateExitDuration)
        }, completion: { [weak self] in self?.pullIndicator.update(excess: 0) })
    }
}

private final class FlippedView: NSView {
    override var isFlipped: Bool { true }
}

extension SidebarView {
    private func wireDrag(_ view: SidebarRowView) {
        guard !isScrollPreview else { return }
        view.onDragPress = { [weak self, weak view] row, point in self?.pressDrag(row: row, view: view, windowPoint: point) }
        view.onDragMove = { [weak self] point in self?.moveDrag(to: self?.dragPoint(point) ?? .zero) }
        view.onDragRelease = { [weak self] point in self?.releaseDrag(at: self?.dragPoint(point) ?? .zero) ?? false }
    }

    private func wireDrag(_ view: FavoriteTile) {
        guard !isScrollPreview else { return }
        view.onDragPress = { [weak self, weak view] row, point in self?.pressDrag(row: row, view: view, windowPoint: point) }
        view.onDragMove = { [weak self] point in self?.moveDrag(to: self?.dragPoint(point) ?? .zero) }
        view.onDragRelease = { [weak self] point in self?.releaseDrag(at: self?.dragPoint(point) ?? .zero) ?? false }
    }

    private func dragPoint(_ point: CGPoint) -> CGPoint {
        let local = convert(point, from: nil)
        return CGPoint(x: local.x, y: bounds.height - local.y)
    }

    private func dragRect(_ view: NSView) -> CGRect {
        let rect = convert(view.bounds, from: view)
        return CGRect(x: rect.minX, y: bounds.height - rect.maxY, width: rect.width, height: rect.height)
    }

    private func nativeDragRect(_ rect: CGRect) -> CGRect {
        CGRect(x: rect.minX, y: bounds.height - rect.maxY, width: rect.width, height: rect.height)
    }

    // The half of the page a sidebar-local drag point is over. Only the zones along the shown
    // split's own axis are offered (design S1): left/right for a horizontal split or a lone tab,
    // top/bottom for a vertical one; the perpendicular zones belong to Convert.
    private func pageHalf(at point: CGPoint) -> PaneDropHalf? {
        guard let pageHalfAt else { return nil }
        let local = NSPoint(x: point.x, y: bounds.height - point.y)
        return pageHalfAt(convert(local, to: nil), dragShownVertical ? .vertical : .horizontal)
    }

    private func pressDrag(row: Row, view: NSView?, windowPoint: CGPoint) {
        guard let view, drag == nil, !dragSettling, !libraryOpen, !createSpaceOpen else { return }
        window?.makeFirstResponder(self)
        tooltip.dismiss()
        guard row.kind != .folder, row.kind != .noTabs else { return }
        finishRowMotion()
        clearScrollPresentation()
        // U25d: the page half splits with the tab that was showing when the drag began — the
        // press selects the dragged row, so the shown tab is read before that happens.
        let shown = snapshot.selectedId
        var item = row
        let models = (snapshotSpace?.pinned ?? []) + (snapshotSpace?.today ?? [])
        var parent = models.first { $0.id == item.parentId }
        while let ancestor = parent {
            if ancestor.kind == .split { item = ancestor }
            parent = models.first { $0.id == ancestor.parentId }
        }
        let source = rowViews[item.id] ?? view
        let point = dragPoint(windowPoint)
        drag = SidebarDragState(inputView: view, row: item, origin: point, originFrame: dragRect(source), position: point)
        dropTarget = .refused
        dragShownPane = shown
        dragShownRow = snapshotSpace.flatMap { ($0.favorites + $0.pinned + $0.today).first { $0.id == shown } }
        // The zone set is fixed for the drag: only the shown split's own axis offers halves.
        dragShownVertical = shown.flatMap { splitIsVertical?($0) } ?? false
        beginDragEvents()
        if row.kind != .folder { select(row); listScroll.stopReveal() }
    }

    private func beginDragEvents() {
        guard let window else { return }
        dragEventMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDragged, .leftMouseUp, .keyDown]) { [weak self] event in
            MainActor.assumeIsolated { self?.takeDragEvent(event) ?? false } ? nil : event
        }
        for (name, object) in [(NSWindow.didResignKeyNotification, window), (NSWindow.willCloseNotification, window),
                               (NSApplication.willHideNotification, NSApp)] as [(Notification.Name, AnyObject?)] {
            dragEndObservers.append(NotificationCenter.default.addObserver(forName: name, object: object, queue: nil) { [weak self] _ in
                MainActor.assumeIsolated { self?.cancelDrag(animated: false) }
            })
        }
    }

    private func endDragEvents() {
        dragTimer?.invalidate()
        dragTimer = nil
        if let dragEventMonitor { NSEvent.removeMonitor(dragEventMonitor) }
        dragEventMonitor = nil
        dragEndObservers.forEach(NotificationCenter.default.removeObserver)
        dragEndObservers.removeAll()
    }

    private func takeDragEvent(_ event: NSEvent) -> Bool {
        guard let drag else { return false }
        if event.type == .keyDown {
            guard event.keyCode == 53 else { return false }
            cancelDrag()
            return true
        }
        guard event.window === window else { return false }
        if event.type == .leftMouseUp { drag.inputView.mouseUp(with: event) } else { drag.inputView.mouseDragged(with: event) }
        return true
    }

    func moveDrag(to position: CGPoint) {
        guard var state = drag, !dragSettling else { return }
        state.position = position
        if !state.active && hypot(position.x - state.origin.x, position.y - state.origin.y) >= SidebarDragMetrics.threshold {
            state.active = true
            let copy = SidebarRowView(row: state.row, selected: true) { _ in }
            copy.dragCopy = true
            copy.acceptsKeyboardFocus = false
            copy.setAccessibilityHidden(true)
            copy.translatesAutoresizingMaskIntoConstraints = true
            copy.frame = nativeDragRect(state.originFrame)
            addSubview(copy)
            // A dragged split draws the same segments as its row does (the U20 board's split row).
            if state.row.kind == .split {
                copy.updateSegments(paneRows(of: state.row.id), active: snapshot.selectedId, crashed: paintedRowPresentation.crashedItems)
                for id in copy.paneIDs { applyPanePresentation(copy, id: id) }
            }
            applyPresentation(copy)
            dragCopyView = copy
            rowViews[state.row.id]?.dragSource = true
            listScroll.stopReveal()
            dragLastTick = dragClock()
            let timer = Timer(timeInterval: 1 / 120, repeats: true) { [weak self] timer in
                guard let self else { timer.invalidate(); return }
                MainActor.assumeIsolated { self.stepDrag() }
            }
            dragTimer = timer
            RunLoop.main.add(timer, forMode: .common)
        }
        drag = state
        guard state.active else { return }
        var frame = state.originFrame
        frame.origin.x += position.x - state.origin.x
        frame.origin.y += position.y - state.origin.y
        dragCopyView?.frame = nativeDragRect(frame)
        dragCopyView?.refreshForeground()
        resolveDrag()
    }

    func dragGeometry() -> SidebarDragGeometry? {
        guard let space = snapshotSpace else { return nil }
        guard let document = listScroll.documentView else { return nil }
        let origin = dragRect(document).origin
        let entries = rowLayout.entries.compactMap { entry -> SidebarDragGeometry.Entry? in
            guard case .row(let row, _) = entry.item else { return nil }
            return .init(row: row, frame: entry.frame(width: document.bounds.width).offsetBy(dx: origin.x, dy: origin.y))
        }
        var favoriteFrame = dragRect(favorites)
        if space.favorites.isEmpty {
            let top = dragRect(urlField).maxY
            favoriteFrame = CGRect(x: favoriteFrame.minX, y: top, width: favoriteFrame.width, height: max(0, favoriteFrame.maxY - top))
        }
        return SidebarDragGeometry(bounds: CGRect(origin: .zero, size: bounds.size), list: dragRect(listScroll), pinnedArea: dragRect(spaceNameRow),
            favorites: favoriteFrame, rows: entries,
            dock: zip(snapshot.spaces, dock.subviews).map { ($0, dragRect($1)) }, space: space)
    }

    private func resolveDrag() {
        guard !dragFolderLayout, let state = drag, state.active, let geometry = dragGeometry() else { return }
        // The page's halves are judged before the sidebar's targets: the pointer is outside the
        // sidebar there, which the sidebar's own resolver calls a refusal. A drop needs a real,
        // different target on the page: a row cannot split with itself, and a split row joins
        // nothing (the core refuses both, so the half is not offered).
        let pane = !privateWindow && state.row.kind == .tab && dragShownPane != nil && dragShownPane != state.row.id
            ? pageHalf(at: state.position) : nil
        let next = pane.map { SidebarDrop.split($0.side) } ?? sidebarLanding(at: state.position, geometry: geometry, dragged: state.row)
        if let folded = state.sprungFolders.reversed().first(where: { entry in
            guard let head = geometry.rows.first(where: { $0.row.id == entry.id })?.frame else { return true }
            let last = geometry.rows.filter {
                ($0.row.kind == .tab || $0.row.kind == .split) && $0.row.id != state.row.id
                    && geometry.isWithin($0.row.id, folder: entry.id)
            }.map(\.frame.midY).max() ?? head.midY
            let inside = next.move.map { geometry.isWithin($0.container, folder: entry.id) } ?? false
            return sidebarShouldRefold(want: (state.position.y - head.midY) / head.height,
                                       last: (last - head.midY) / head.height, landsInside: inside)
        }) {
            changeDragFolders(at: folded.id, opening: false) {
                drag?.sprungFolders.removeAll { geometry.isWithin($0.id, folder: folded.id) }
            }
            resolveDrag()
            return
        }
        if let feedback = next.haptic(from: dropTarget, today: geometry.space.todayId) {
            NSHapticFeedbackManager.defaultPerformer.perform(feedback, performanceTime: .now)
        }
        dropTarget = next
        drag?.folderHover.aim(at: sidebarSpringCandidate(drop: next, rows: geometry.rows), now: dragClock())
        showPaneDrop?(pane)
        if pane != nil {
            setRefusedDock(nil)
            for row in rowViews.values { row.dropHovered = false }
            dropIndicator.removeFromSuperlayer()
            return
        }
        let refused = geometry.dock.firstIndex { $0.frame.contains(state.position) && $0.space.profileKey != geometry.space.profileKey }
        setRefusedDock(refused)
        let favoriteIndex: Int?
        if case .favorites(_, let index) = dropTarget { favoriteIndex = index } else { favoriteIndex = nil }
        if favoriteIndex != dragFavoriteIndex {
            dragFavoriteIndex = favoriteIndex
            reloadFavorites()
            layoutSubtreeIfNeeded()
        }
        for row in rowViews.values { row.dropHovered = dropTarget == .folder(row.row.id) }
        dropIndicator.removeFromSuperlayer()
        dropIndicator.frame = bounds
        if case .insert(_, _, let y, let depth) = dropTarget {
            let x = SidebarDragMetrics.lineLeading + 16 * CGFloat(depth)
            let nativeY = bounds.height - y
            let path = CGMutablePath()
            path.move(to: CGPoint(x: x + SidebarDragMetrics.ringDiameter / 2, y: nativeY))
            path.addLine(to: CGPoint(x: bounds.width - SidebarDragMetrics.lineTrailing, y: nativeY))
            let diameter = SidebarDragMetrics.ringDiameter - SidebarDragMetrics.lineWidth
            path.addEllipse(in: CGRect(x: x - diameter / 2, y: nativeY - diameter / 2, width: diameter, height: diameter))
            dropIndicator.path = path
            dropIndicator.zPosition = 1
            dropIndicator.lineWidth = SidebarDragMetrics.lineWidth
            dropIndicator.fillColor = NSColor.clear.cgColor
            effectiveAppearance.performAsCurrentDrawingAppearance {
                dropIndicator.strokeColor = NSColor.labelColor.withAlphaComponent(0.95).cgColor
            }
            layer?.addSublayer(dropIndicator)
        }
    }

    private func sidebarLanding(at point: CGPoint, geometry: SidebarDragGeometry, dragged: Row) -> SidebarDrop {
        if geometry.list.contains(point), let state = drag {
            for entry in state.sprungFolders.reversed() {
                guard let head = geometry.rows.first(where: { $0.row.id == entry.id })?.frame,
                      sidebarAimsIntoSprung(want: (point.y - head.midY) / head.height,
                                             alreadyAimingInside: dropTarget.folder == entry.id) else { continue }
                return .folder(entry.id)
            }
        }
        return resolveSidebarDrop(position: point, geometry: geometry, dragged: dragged)
    }

    private func changeDragFolders(at id: String, opening: Bool, change: () -> Void) {
        dragFolderLayout = true
        defer { dragFolderLayout = false }
        let animate = !dragReduceMotion()
        let before = animate ? Dictionary(uniqueKeysWithValues: rows.arrangedSubviews.map {
            (ObjectIdentifier($0), presentedFrame($0).minY)
        }) : [:]
        let head = rowViews[id].flatMap { before[ObjectIdentifier($0)] }
        change()
        let duration = opening ? 0.22 : 0.14
        let timing = opening
            ? CAMediaTimingFunction(controlPoints: 0.2, 0.8, 0.2, 1)
            : CAMediaTimingFunction(controlPoints: 0, 0, 0.58, 1)
        if animate, !opening, let headView = rowViews[id], let document = listScroll.documentView {
            let pinned = Set(snapshotSpace?.pinned.map(\.id) ?? [])
            let clip = listScroll.contentView
            let headY = document.convert(headView.bounds, from: headView).midY
            for (id, view) in rowViews where view.pinned && !pinned.contains(id) {
                let frame = document.convert(presentedFrame(view), from: self)
                guard document.convert(clip.bounds, from: clip).intersects(frame) else { continue }
                rowViews.removeValue(forKey: id)
                view.layer?.removeAnimation(forKey: "row.close.move")
                rows.removeArrangedSubview(view)
                view.removeFromSuperview()
                view.translatesAutoresizingMaskIntoConstraints = true
                document.addSubview(view)
                view.frame = frame
                view.acceptsKeyboardFocus = false
                view.setAccessibilityHidden(true)
                let slide = CABasicAnimation(keyPath: "transform.translation.y")
                slide.fromValue = 0
                slide.toValue = headY - frame.midY
                slide.duration = duration
                let fade = CABasicAnimation(keyPath: "opacity")
                fade.fromValue = 1
                fade.toValue = 0
                fade.duration = duration
                let fold = CAAnimationGroup()
                fold.animations = [slide, fade]
                fold.duration = duration
                fold.timingFunction = timing
                CATransaction.begin()
                CATransaction.setCompletionBlock {
                    Task { @MainActor in view.removeFromSuperview() }
                }
                view.layer?.opacity = 0
                view.layer?.add(fold, forKey: "drag.folder.shut")
                CATransaction.commit()
            }
        }
        reload()
        layoutSubtreeIfNeeded()
        guard animate else { return }
        for view in rows.arrangedSubviews {
            view.layer?.removeAnimation(forKey: "row.close.move")
            guard let oldY = before[ObjectIdentifier(view)] ?? head else { continue }
            let offset = oldY - convert(view.frame, from: view.superview).minY
            guard abs(offset) > 0.01 else { continue }
            let animation = CABasicAnimation(keyPath: "transform.translation.y")
            animation.fromValue = offset
            animation.toValue = 0
            animation.duration = duration
            animation.timingFunction = timing
            view.layer?.add(animation, forKey: "row.close.move")
        }
    }

    private func setRefusedDock(_ index: Int?) {
        guard index != refusedDockIndex else { return }
        refusedDockIndex = index
        for (i, view) in dock.subviews.enumerated() { (view as? SpaceDockButton)?.refused = i == index }
        dockCursor(index != nil)
    }

    func stepDrag() {
        guard let state = drag, state.active, !dragSettling, let geometry = dragGeometry() else { return }
        let now = dragClock()
        let elapsed = max(0, min(0.1, now - dragLastTick))
        dragLastTick = now
        if geometry.list.contains(state.position) {
            let edge = SidebarDragMetrics.autoscrollEdge
            let delta: CGFloat = state.position.y < geometry.list.minY + edge ? -1 : state.position.y > geometry.list.maxY - edge ? 1 : 0
            if delta != 0 { listScroll.move(to: listScroll.contentView.bounds.minY + delta * SidebarDragMetrics.autoscrollSpeed * elapsed) }
        }
        resolveDrag()
        guard let id = drag?.folderHover.ready(now: dragClock()), let attempt = drag?.folderHover.attempt else { return }
        let generation = dragGeneration
        let pinned = snapshot.spaces[spaceIndex].pinned
        onFolderDragRows?(id) { [weak self] rows in
            guard let self, !rows.isEmpty, self.dragGeneration == generation, !self.dragSettling,
                  self.drag?.folderHover.attempt == attempt, self.drag?.folderHover.folder == id,
                  self.snapshot.spaces.indices.contains(self.spaceIndex),
                  self.snapshot.spaces[self.spaceIndex].pinned == pinned else { return }
            NSHapticFeedbackManager.defaultPerformer.perform(.levelChange, performanceTime: .now)
            self.changeDragFolders(at: id, opening: true) {
                self.drag?.sprungFolders.append((id: id, rows: rows))
            }
            self.resolveDrag()
        }
    }

    @discardableResult
    func releaseDrag(at position: CGPoint) -> Bool {
        guard let state = drag else { return false }
        guard state.active else {
            endDragEvents()
            drag = nil
            refreshPointer()
            notifyAutoArchiveReady()
            return state.row.kind != .folder
        }
        moveDrag(to: position)
        endDragEvents()
        let target = dropTarget
        dropIndicator.removeFromSuperlayer()
        showPaneDrop?(nil)
        dragSettling = true
        if case .split(let side) = target, let onMakeSplit, let shown = dragShownPane, !privateWindow {
            // The page half makes a split with the tab that was showing when the drag began; a
            // refusal (same row, another list, a private window) sends the copy back like any
            // other refused drop.
            let generation = dragGeneration
            onMakeSplit(state.row.id, shown, side) { [weak self] snapshot in
                guard let self, self.dragGeneration == generation else { return }
                if let snapshot {
                    self.replaceSnapshot(snapshot)
                    self.revealSelection(animated: false)
                } else { self.showPageBeforeDrag() }
                self.settleDrag(accepted: snapshot != nil)
            }
        } else if let move = target.move, let onMove {
            let pinSpace = pinFromTodaySpace(id: state.row.id, container: move.container)
            let generation = dragGeneration
            let openFolder = target.folder != nil || (dragGeometry().map { geometry in
                drag?.sprungFolders.contains { geometry.isWithin(move.container, folder: $0.id) } == true
            } ?? false)
            onMove(state.row.id, move.container, move.index, openFolder) { [weak self] snapshot in
                guard let self, self.dragGeneration == generation else { return }
                if let snapshot {
                    self.drag?.sprungFolders.removeAll()
                    self.replaceSnapshot(snapshot)
                    self.showPinHint(id: state.row.id, space: pinSpace)
                }
                self.settleDrag(accepted: snapshot != nil)
            }
        } else {
            if pageHalf(at: position) != nil { showPageBeforeDrag() }
            settleDrag(accepted: false)
        }
        return true
    }

    private func showPageBeforeDrag() {
        guard let dragged = drag?.row, let shown = dragShownRow, let selected = snapshot.selectedId, selected != shown.id,
              selected == dragged.id || paneRows(of: dragged.id).contains(where: { $0.id == selected }) else { return }
        select(shown)
        listScroll.stopReveal()
    }

    private func cancelDrag(animated: Bool = true) {
        guard drag != nil, !dragSettling else { return }
        dragGeneration += 1
        endDragEvents()
        (drag?.inputView as? SidebarRowView)?.cancelPress()
        dropTarget = .refused
        dropIndicator.removeFromSuperlayer()
        showPaneDrop?(nil)
        dragSettling = true
        settleDrag(accepted: false, animated: animated)
    }

    private func settleDrag(accepted: Bool, animated: Bool = true) {
        setRefusedDock(nil)
        guard let state = drag else { return }
        if let first = state.sprungFolders.first {
            changeDragFolders(at: first.id, opening: false) { drag?.sprungFolders.removeAll() }
        }
        if dragFavoriteIndex != nil {
            dragFavoriteIndex = nil
            reloadFavorites()
        }
        layoutSubtreeIfNeeded()
        let destination: CGRect
        if accepted, case .dock(let space, _, _) = dropTarget,
           let index = snapshot.spaces.firstIndex(where: { $0.id == space }), dock.subviews.indices.contains(index) {
            destination = dragRect(dock.subviews[index])
        } else if accepted, let view = rowViews[state.row.id] ?? splitOwners[state.row.id].flatMap({ rowViews[$0] }) ?? favoriteTiles[state.row.id] { destination = dragRect(view) }
        else { destination = state.originFrame }
        guard animated, let copy = dragCopyView, !dragReduceMotion() else { finishDrag(); return }
        let from = copy.layer?.presentation()?.position ?? copy.layer?.position ?? .zero
        copy.frame = nativeDragRect(destination)
        let animation = CABasicAnimation(keyPath: "position")
        animation.fromValue = NSValue(point: from)
        animation.toValue = NSValue(point: copy.layer?.position ?? .zero)
        animation.duration = SidebarDragMetrics.settleDuration
        animation.timingFunction = CAMediaTimingFunction(name: .easeOut)
        let generation = dragGeneration
        CATransaction.begin()
        CATransaction.setCompletionBlock { [weak self] in
            Task { @MainActor in
                guard let self, self.dragGeneration == generation else { return }
                self.finishDrag()
            }
        }
        copy.layer?.add(animation, forKey: "drag.settle")
        CATransaction.commit()
    }

    private func finishDrag() {
        setRefusedDock(nil)
        dragGeneration += 1
        dragCopyView?.removeFromSuperview()
        dragCopyView = nil
        drag = nil
        dragSettling = false
        dragShownPane = nil
        dragShownRow = nil
        dragShownVertical = false
        showPaneDrop?(nil)
        for row in rowViews.values { row.dragSource = false; row.dropHovered = false }
        tooltip.dismiss()
        refreshPointer()
        notifyAutoArchiveReady()
        scheduleScrollPrebuild()
    }
}

@MainActor
private final class SidebarMenuItem: NSMenuItem {
    private let perform: () -> Void
    init(_ title: String, enabled: Bool = true, perform: @escaping () -> Void) {
        self.perform = perform
        super.init(title: title, action: #selector(invoke), keyEquivalent: "")
        target = self
        isEnabled = enabled
    }
    @available(*, unavailable)
    required init(coder: NSCoder) { fatalError("init(coder:) is not used") }
    @objc private func invoke() { perform() }
}

extension SidebarView: NSMenuDelegate {
    public func menuWillOpen(_ menu: NSMenu) { tooltip.menuTracking = true }
    public func menuDidClose(_ menu: NSMenu) { tooltip.menuTracking = false; refreshPointer(); notifyAutoArchiveReady() }

    private func itemMenu(kind: String = "item", id: String? = nil, _ items: [NSMenuItem]) -> NSMenu {
        let menu = NSMenu()
        menu.autoenablesItems = false
        menu.delegate = self
        items.forEach(menu.addItem)
        if !privateWindow, let id, let sync = archiveSync, sync.keptHere(kind: kind, id: id) {
            menu.addItem(.separator())
            menu.addItem(SidebarMenuItem("Include in Sync Again…") { [weak self] in
                guard let window = self?.window else { return }
                LocalSyncReview.present([.init(kind: kind, schema: 1, id: id)], sync: sync, in: window)
            })
        }
        shortcutMenus.add(menu)
        KeyBindingsModel.apply(keyBindings, to: menu)
        return menu
    }

    private func copyItem(_ row: Row) -> NSMenuItem {
        SidebarMenuItem("Copy Link", enabled: row.url != nil) { [weak self] in
            guard let self, let url = row.url else { return }
            self.copyLink(url)
        }
    }

    private func renameItem(_ row: Row) -> NSMenuItem {
        SidebarMenuItem("Rename…") { [weak self] in self?.beginRename(id: row.id) }
    }

    private func duplicateItem(_ row: Row) -> NSMenuItem {
        SidebarMenuItem("Duplicate") { [weak self] in self?.performEdit(.duplicate(id: row.id)) }
    }

    // P5d: Arc's Add Split View on a lone tab. It runs the segment menu's Add Right Split on the
    // row, so a lone row is wrapped in a new split by the same core op (the new pane opens the New
    // Tab page and takes the focus); the identifier carries the table's ⌃⇧= onto the menu item.
    private func addSplitViewItem(_ row: Row) -> NSMenuItem {
        let item = SidebarMenuItem("Add Split View", enabled: !privateWindow || isInToday(row.id)) { [weak self] in
            self?.onPaneCommand?(.addRight, row.id)
        }
        item.identifier = NSUserInterfaceItemIdentifier("add_split_view")
        return item
    }

    private func moveItem(_ row: Row, allowsNewSpace: Bool = false) -> NSMenuItem {
        let item = NSMenuItem(title: "Move to", action: nil, keyEquivalent: "")
        let targets = snapshot.spaces.filter { $0.profileKey == snapshotSpace?.profileKey && $0.id != snapshotSpace?.id }
        let menu = NSMenu()
        menu.autoenablesItems = false
        for target in targets {
            menu.addItem(SidebarMenuItem(target.title) { [weak self] in
                guard let self else { return }
                let pinned = row.kind == .folder || self.snapshotSpace?.pinned.contains { $0.id == row.id } == true || self.snapshotSpace?.favorites.contains { $0.id == row.id } == true
                let container = pinned ? target.pinnedId : target.todayId
                let index = Int(pinned ? target.pinnedCount : target.todayCount)
                self.menuMove(row.id, container: container, index: index)
            })
        }
        if allowsNewSpace {
            menu.addItem(SidebarMenuItem("New Space…", enabled: onCreateSpace != nil && onMove != nil) { [weak self] in
                guard let self, self.onCreateSpace != nil, self.onMove != nil,
                      let space = self.snapshotSpace,
                      space.today.contains(where: { $0.id == row.id && $0.parentId == space.todayId }) else { return }
                self.tabForNewSpace = row.id
                self.setCreateSpaceOpen(true)
            })
        }
        item.submenu = menu
        item.isEnabled = !menu.items.isEmpty
        return item
    }

    func todayMenu(row: Row) -> NSMenu {
        if privateWindow {
            // A private Today row closes (removal, no archive entry) and has no duplicate,
            // folder or other-space move. P5d: it splits like any Today row, since the core
            // admits every private row to Today and the segment menu already splits it there.
            return itemMenu([copyItem(row), renameItem(row), addSplitViewItem(row),
                             SidebarMenuItem("Close Tab") { [weak self] in self?.onClose?(row.id) }])
        }
        let url = row.url.flatMap { URL(string: $0) }.flatMap { $0.scheme == nil ? nil : $0 }
        let share = SidebarMenuItem("Share", enabled: url != nil) { [weak self] in
            guard let self, let url else { return }
            let anchor = self.rowViews[row.id] as NSView? ?? self
            let link: Any = url.isFileURL ? url.absoluteString as Any : url
            NSSharingServicePicker(items: [link]).show(relativeTo: anchor.bounds, of: anchor, preferredEdge: .maxX)
        }
        return itemMenu(id: row.id, [copyItem(row), share, renameItem(row), duplicateItem(row), addSplitViewItem(row), moveItem(row, allowsNewSpace: true),
                         SidebarMenuItem("Archive Tab") { [weak self] in self?.onArchive?(row.id) },
                         SidebarMenuItem("Archive Tabs Below", enabled: hasTodayTabsBelow(row.id)) { [weak self] in
                             guard let self, let space = self.snapshotSpace, self.hasTodayTabsBelow(row.id) else { return }
                             self.onArchiveTabsBelow?(space.id, row.id)
                         }])
    }

    private func hasTodayTabsBelow(_ id: String) -> Bool {
        guard let space = snapshotSpace,
              let index = space.today.firstIndex(where: { $0.id == id && $0.parentId == space.todayId }) else { return false }
        return space.today.dropFirst(index + 1).contains { $0.parentId == space.todayId && ($0.kind == .tab || $0.kind == .split) }
    }

    private func editPinnedPage(_ row: Row, value: String, error: String? = nil) {
        guard let window, let resolvePinnedPageURL else { return }
        let alert = NSAlert()
        alert.messageText = "Edit Pinned Page"
        alert.informativeText = error ?? "Change the URL this tab opens when loaded from its pin."
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
        field.stringValue = value
        field.setAccessibilityLabel("Pinned page URL")
        alert.accessoryView = field
        alert.window.initialFirstResponder = field
        alert.addButton(withTitle: "Save").keyEquivalent = "\r"
        alert.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
        alert.beginSheetModal(for: window) { [weak self] result in
            guard result == .alertFirstButtonReturn else { return }
            let value = field.stringValue
            resolvePinnedPageURL(value) { [weak self] result in
                switch result {
                case .success(let url?):
                    if url != row.url { self?.performEdit(.setPinnedURL(id: row.id, url: url)) }
                case .success(nil):
                    self?.editPinnedPage(row, value: value, error: "Enter a page address, such as example.com.")
                case .failure:
                    self?.editPinnedPage(row, value: value, error: "The page address couldn’t be checked. Try again.")
                }
            }
        }
    }

    func pinnedMenu(row: Row) -> NSMenu {
        // D2: the mock's close item sits before "Remove Pin", and its words and action follow
        // the row's load state through the same rule as the hover button.
        let target = closeTarget(for: row.id)
        let archives = target?.action == .archive
        let close = SidebarMenuItem(archives ? "Archive Tab" : "Close Tab") { [weak self] in
            guard let self, let id = target?.id else { return }
            if archives { self.onArchive?(id) } else { self.onClose?(id) }
        }
        close.identifier = NSUserInterfaceItemIdentifier("close_tab")
        let editPage = SidebarMenuItem("Edit Pinned Page", enabled: row.url != nil) { [weak self] in
            guard let value = row.url else { return }
            self?.editPinnedPage(row, value: value)
        }
        return itemMenu(id: row.id, [copyItem(row), renameItem(row), duplicateItem(row), addSplitViewItem(row), editPage, moveItem(row), close,
                         SidebarMenuItem("Remove Pin") { [weak self] in
                             guard let self, let container = self.snapshotSpace?.todayId else { return }
                             self.menuMove(row.id, container: container, index: 0)
                         }])
    }

    func favoriteMenu(row: Row) -> NSMenu {
        let close = SidebarMenuItem("Close Tab", enabled: pageCommandsAllowed) { [weak self] in
            guard self?.pageCommandsAllowed == true else { return }
            self?.onClose?(row.id)
        }
        close.identifier = NSUserInterfaceItemIdentifier("close_tab")
        return itemMenu(id: row.id, [copyItem(row), renameItem(row), moveItem(row), close,
                  SidebarMenuItem("Remove Favorite") { [weak self] in self?.onRemoveFavorite?(row.id) }])
    }

    func folderMenu(row: Row) -> NSMenu {
        itemMenu(id: row.id, [SidebarMenuItem("New Nested Folder…") { [weak self] in self?.createFolder(in: row.id) },
                  renameItem(row), duplicateItem(row), moveItem(row),
                  SidebarMenuItem("Delete") { [weak self] in self?.deleteFolder(row) }])
    }

    // The split row's panes, in row order: a nested split contributes its own leaves.
    public func paneRows(of split: String) -> [Row] {
        let all = (snapshotSpace?.pinned ?? []) + (snapshotSpace?.today ?? [])
        func leaves(_ id: String) -> [Row] {
            all.filter { $0.parentId == id }.flatMap { $0.kind == .split ? leaves($0.id) : ($0.kind == .tab ? [$0] : []) }
        }
        return leaves(split)
    }

    // U26f: the core's private admission (admit_today) in sidebar terms — a pane may be edited
    // only when its outermost row is in the shown space's Today. Every row of a private window is
    // in Today today, but the rule is the core's, so the menu answers it rather than assuming it.
    private func isInToday(_ id: String) -> Bool {
        guard let space = snapshotSpace else { return false }
        let all = space.pinned + space.today
        guard var row = all.first(where: { $0.id == id }) else { return false }
        while let ancestor = all.first(where: { $0.id == row.parentId }) { row = ancestor }
        return space.today.contains { $0.id == row.id }
    }

    // U25d D7: the segment menu on the pane that was right-clicked. Move's words follow the
    // split's axis, Add names the side the new pane joins, Convert names the axis it switches to,
    // and Close Pane carries the close binding's caps. A private window keeps the menu but
    // disables every pane op outside its Today (the core refuses those).
    func splitMenu(row: Row, pane: Row?) -> NSMenu {
        let members = paneRows(of: row.id)
        guard let focused = pane ?? members.first else { return itemMenu([]) }
        let admitted = !privateWindow || isInToday(focused.id)
        let index = members.firstIndex { $0.id == focused.id } ?? 0
        let vertical = splitIsVertical?(row.id) ?? false
        let close = paneItem("Close Pane", image: "xmark", identifier: "close_tab", enabled: admitted) { [weak self] in
            self?.onPaneCommand?(.close, focused.id)
        }
        let moveBack = paneItem(vertical ? "Move Up" : "Move Left", image: vertical ? "arrow.up" : "arrow.left",
                                enabled: admitted && index > 0) { [weak self] in self?.onPaneCommand?(.moveBackward, focused.id) }
        let moveForward = paneItem(vertical ? "Move Down" : "Move Right", image: vertical ? "arrow.down" : "arrow.right",
                                   enabled: admitted && index + 1 < members.count) { [weak self] in self?.onPaneCommand?(.moveForward, focused.id) }
        return itemMenu(id: focused.id, [
            moveBack, moveForward, NSMenuItem.separator(),
            paneItem("Add Right Split", image: "rectangle.righthalf.inset.filled", enabled: admitted) { [weak self] in self?.onPaneCommand?(.addRight, focused.id) },
            paneItem("Add Left Split", image: "rectangle.lefthalf.inset.filled", enabled: admitted) { [weak self] in self?.onPaneCommand?(.addLeft, focused.id) },
            paneItem("Separate Tab from Split", image: "arrow.up.right.square", enabled: admitted) { [weak self] in self?.onPaneCommand?(.separate, focused.id) },
            paneItem(vertical ? "Convert to Horizontal Split View" : "Convert to Vertical Split View",
                     image: vertical ? "rectangle.split.2x1" : "rectangle.split.1x2", enabled: admitted) { [weak self] in self?.onPaneCommand?(.convert, focused.id) },
            NSMenuItem.separator(), close,
        ])
    }

    private func paneItem(_ title: String, image: String, identifier: String? = nil, enabled: Bool = true,
                          perform: @escaping () -> Void) -> NSMenuItem {
        let item = SidebarMenuItem(title, enabled: enabled, perform: perform)
        item.image = NSImage(systemSymbolName: image, accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 13, weight: .regular))
        if let identifier { item.identifier = NSUserInterfaceItemIdentifier(identifier) }
        return item
    }

    public func dockMenuItems(for spaceID: String) -> [NSMenuItem] {
        spaceMenu(spaceID: spaceID).items
    }

    func spaceMenu(spaceID: String, anchor: NSView? = nil) -> NSMenu {
        let space = snapshot.spaces.first { $0.id == spaceID }
        return itemMenu(kind: "space", id: spaceID, [
            SidebarMenuItem("Rename Space…", enabled: space != nil) { [weak self] in self?.renameSpace(spaceID) },
            SidebarMenuItem("Edit Look…", enabled: space != nil) { [weak self] in self?.editLook(spaceID, anchor: anchor) },
            SidebarMenuItem("Space Settings…", enabled: space != nil) { [weak self] in self?.onSpaceSettings?(spaceID) },
            .separator(),
            SidebarMenuItem("New Folder", enabled: space != nil && snapshotSpace != nil) { [weak self] in
                guard let self, let index = self.snapshot.spaces.firstIndex(where: { $0.id == spaceID }) else { return }
                if self.spaceIndex != index || self.libraryOpen || self.createSpaceOpen { self.dockClicked(self.dock.subviews[index] as! NSButton) }
                self.newFolder(nil)
            },
            .separator(),
            SidebarMenuItem("Delete Space…", enabled: space != nil && snapshot.spaces.count > 1) { [weak self] in self?.confirmSpaceDelete(spaceID) },
        ])
    }

    public func renameShownSpace() {
        if let id = snapshotSpace?.id { renameSpace(id) }
    }

    private func renameSpace(_ id: String) {
        guard let index = snapshot.spaces.firstIndex(where: { $0.id == id }) else { return }
        renameGeneration += 1
        if spaceIndex != index || libraryOpen || createSpaceOpen { dockClicked(dock.subviews[index] as! NSButton) }
        spaceNameRow.finishRename(commit: true)
        spaceNameRow.beginRename { [weak self] title, done in
            guard let save = self?.onRenameSpace else { done(false); return }
            save(id, title, done)
        }
        spaceRenameField = spaceNameRow.renameField
    }

    private func spaceRenameEnded() {
        spaceRenameField = nil
        notifyAutoArchiveReady()
    }

    // S1/S2: the chevron and a click on the row toggle the pinned section; the record is the
    // core's per-space, device-only one (part 1), and the edit's snapshot carries the new
    // `pinned_collapsed`, so the chevron follows the core rather than a local copy.
    public func isSectionCollapsed(_ spaceID: String) -> Bool {
        snapshot.spaces.first { $0.id == spaceID }?.pinnedCollapsed ?? false
    }

    public func toggleSection() {
        guard let space = snapshotSpace else { return }
        setSectionCollapsed(!isSectionCollapsed(space.id), spaceID: space.id)
    }

    public func setSectionCollapsed(_ collapsed: Bool, spaceID: String) {
        guard collapsed != isSectionCollapsed(spaceID) else { return }
        performEdit(.collapseSection(spaceID: spaceID, collapsed: collapsed))
    }

    // D13: the popover anchors to the row's … or right-click when the menu came from there,
    // and to the dock cell when it came from the cell (U22's entry).
    private func editLook(_ id: String, anchor: NSView?) {
        guard let index = snapshot.spaces.firstIndex(where: { $0.id == id }),
              dock.subviews.indices.contains(index), let settings = lookSettings else { return }
        dockLookPopover.performClose(nil)
        settings.update(snapshot: snapshot)
        let editor = LookEditorModel(settings: settings, space: snapshot.spaces[index])
        dockLookEditor = editor
        dockLookPopover.behavior = .transient
        dockLookPopover.delegate = self
        dockLookPopover.contentViewController = NSHostingController(rootView: LookPopoverView(model: editor))
        let view = anchor ?? dock.subviews[index]
        dockLookPopover.show(relativeTo: view.bounds, of: view, preferredEdge: .maxY)
    }

    // Preflight check 9: the look probe opens the popover from the space name row's Edit
    // Look… (the right-click path, without a menu tracking loop) instead of the Settings
    // window's anchor. Settings › Spaces keeps its own anchor.
    public func openLookForCheck() -> LookCheckProbe? {
        guard let space = snapshotSpace else { return nil }
        let menu = spaceMenu(spaceID: space.id, anchor: spaceNameRow)
        guard let item = menu.items.first(where: { $0.title == "Edit Look…" }), let action = item.action else { return nil }
        NSApp.sendAction(action, to: item.target, from: item)
        guard dockLookPopover.isShown else { return nil }
        return lookCheckProbe()
    }

    public func lookCheckProbe() -> LookCheckProbe? {
        guard dockLookPopover.isShown else { return nil }
        return LookCheckProbe(popover: dockLookPopover, editor: { [weak self] in self?.dockLookEditor })
    }

    public func showLookFromRow(_ id: String? = nil) { editLook(id ?? snapshotSpace?.id ?? "", anchor: spaceNameRow) }

    private func confirmSpaceDelete(_ id: String) {
        guard snapshot.spaces.count > 1, snapshot.spaces.contains(where: { $0.id == id }), let window else { return }
        let alert = NSAlert()
        alert.messageText = "Delete Space?"
        alert.informativeText = "Its favorites, pinned tabs, and Today tabs will move to the Archive. This cannot be undone."
        let delete = alert.addButton(withTitle: "Delete Space")
        delete.hasDestructiveAction = true
        alert.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
        alert.beginSheetModal(for: window) { [weak self] result in
            if result == .alertFirstButtonReturn { self?.onDeleteSpace?(id) }
        }
    }

    func emptyAreaMenu() -> NSMenu {
        itemMenu([SidebarMenuItem("New Folder", enabled: snapshotSpace != nil) { [weak self] in self?.newFolder(nil) }])
    }

    override public func menu(for event: NSEvent) -> NSMenu? {
        guard !isScrollPreview, !libraryOpen, !createSpaceOpen else { return nil }
        return emptyAreaMenu()
    }

    private func pinFromTodaySpace(id: String, container: String) -> String? {
        guard let space = snapshotSpace, space.today.contains(where: { $0.id == id }),
              container == space.pinnedId || space.pinned.contains(where: { $0.id == container && $0.kind == .folder }) else { return nil }
        return space.id
    }

    private func showPinHint(id: String, space: String?) {
        // The trace sits before the guard: a pin that asks for the hint and is refused is as
        // much the answer as one that hides it later.
        let shown = space.map { snapshotSpace?.id == $0 } ?? false
        if PinHintTrace.enabled {
            FileHandle.standardError.write(Data("ararat-trace: pin-hint arm id=\(id) space=\(space ?? "nil") shown=\(shown) pinned=\(rowViews[id]?.pinned ?? false) selected=\(selectedID == id) selectedID=\(selectedID ?? "nil") store_selected=\(snapshot.selectedId ?? "nil") rename=\(renamingID ?? "nil")\n".utf8))
        }
        guard shown else { return }
        pendingPinHint = (id, selectedID)
        showPendingPinHint()
    }

    private func showPendingPinHint() {
        guard let pending = pendingPinHint else { return }
        guard let row = rowViews[pending.id], row.pinned, row.row.kind == .tab, renamingID == nil else {
            pendingPinHint = nil
            return
        }
        if selectedID == pending.id {
            pendingPinHint = nil
            row.showRenameHint()
        } else if selectedID != pending.staleSelection {
            pendingPinHint = nil
        }
    }

    private func menuMove(_ id: String, container: String, index: Int) {
        onMove?(id, container, index, false) { [weak self] snapshot in
            if let snapshot { self?.replaceSnapshot(snapshot) }
        }
    }

    private var organizeFolder: Row? {
        guard let space = snapshotSpace else { return nil }
        let rows = space.favorites + space.pinned + space.today
        if let focused = window?.firstResponder as? SidebarRowView,
           let folder = rows.first(where: { $0.id == focused.row.id && $0.kind == .folder }) { return folder }
        guard let selected = rows.first(where: { $0.id == selectedID && $0.kind == .tab }) else { return nil }
        var parent = selected.parentId
        while let item = rows.first(where: { $0.id == parent }) {
            if item.kind == .folder { return item }
            parent = item.parentId
        }
        return nil
    }

    public var canDeleteOrganizeFolder: Bool { pageCommandsAllowed && !libraryOpen && organizeFolder != nil }

    public func organize(command: String) {
        guard pageCommandsAllowed, !libraryOpen else { return }
        guard let space = snapshotSpace else { return }
        let focused = (window?.firstResponder as? SidebarRowView)?.row
        let rows = space.favorites + space.pinned + space.today
        let row = rows.first { $0.id == focused?.id } ?? rows.first { $0.id == selectedID }
        if command == "new_folder" {
            createFolder(in: row?.kind == .folder ? row!.id : space.pinnedId)
            return
        }
        guard let row else { return }
        switch command {
        case "duplicate":
            guard row.kind != .split, !space.favorites.contains(where: { $0.id == row.id }) else { return }
            performEdit(.duplicate(id: row.id))
        case "rename":
            guard let target = (focused?.kind == .folder ? rows.first { $0.id == focused?.id } : rows.first { $0.id == selectedID && $0.kind == .tab }) else { return }
            beginRename(id: target.id)
        case "delete_folder":
            if let folder = organizeFolder { deleteFolder(folder) }
        default:
            guard command.hasPrefix("move_to_space_"),
                  let number = Int(command.dropFirst("move_to_space_".count)),
                  snapshot.spaces.indices.contains(number - 1) else { return }
            let target = snapshot.spaces[number - 1]
            guard target.id != space.id, target.profileKey == space.profileKey else { return }
            if space.favorites.contains(where: { $0.id == row.id }) {
                guard let container = target.favoritesId else { return }
                menuMove(row.id, container: container, index: target.favorites.count)
                return
            }
            let pinned = !space.today.contains { $0.id == row.id }
            menuMove(row.id, container: pinned ? target.pinnedId : target.todayId,
                     index: Int(pinned ? target.pinnedCount : target.todayCount))
        }
    }

    func performEdit(_ edit: SidebarItemEdit, completion: ((Bool) -> Void)? = nil) {
        guard let onItemEdit else { completion?(false); return }
        onItemEdit(edit) { [weak self] snapshot in
            if let snapshot { self?.replaceSnapshot(snapshot) }
            completion?(snapshot != nil)
        }
    }

    @objc func newFolder(_ sender: Any?) {
        guard let space = snapshotSpace else { return }
        createFolder(in: space.pinnedId)
    }

    func createFolder(in container: String) {
        let generation = renameGeneration
        createFolder(in: container) { [weak self, weak origin = window] id in
            guard let self, let origin, self.window === origin, self.renameGeneration == generation else { return }
            let wasKey = origin.isKeyWindow
            self.deferredFocus.request(from: self) { [weak self] window in
                guard let self, self.renameGeneration == generation,
                      self.rowViews[id]?.row.kind == .folder,
                      wasKey || (self.renamingID == nil && self.spaceRenameField == nil &&
                                 !self.libraryOpen && !self.createSpaceOpen &&
                                 WorkspaceCommands.allowsPageCommand(window.firstResponder)) else { return }
                self.beginRename(id: id)
            }
        }
    }

    private func createFolder(in container: String, didCreate: @escaping (String) -> Void) {
        guard let space = snapshotSpace else { return }
        let id = UUID().uuidString
        // Why not count every row: the open, empty folder's "No tabs" marker is not an item,
        // so it has no index of its own to land after.
        let index = container == space.pinnedId ? Int(space.pinnedCount)
            : (space.pinned.filter { $0.parentId == container && $0.kind != .noTabs }.map { Int($0.siblingIndex) + 1 }.max() ?? 0)
        // Why not use the visible child count: collapsed folders omit their children.
        if let folder = space.pinned.first(where: { $0.id == container }), folder.collapsed {
            performEdit(.collapse(id: container, collapsed: false)) { [weak self] success in
                if success { self?.createFolder(in: container, didCreate: didCreate) }
            }
            return
        }
        performEdit(.createFolder(id: id, container: container, index: index)) { success in
            if success { didCreate(id) }
        }
    }

    func beginRename(id: String) {
        pendingPinHint = nil
        if let old = renamingID, old != id {
            rowViews[old]?.finishRename(commit: true)
            favoriteTiles[old]?.renameField?.finish(commit: true)
        }
        tooltip.dismiss()
        if rowViews[id] == nil, let frame = listRowFrame(id) {
            listScroll.reveal(frame, animated: false)
        }
        if let view = rowViews[id] {
            renameGeneration += 1
            renamingID = id
            view.beginRename()
        } else if let tile = favoriteTiles[id] {
            renameGeneration += 1
            renamingID = id
            tile.beginRename { [weak self, weak tile] title, done in
                guard let self, let tile else { done(false); return }
                self.commitRename(row: tile.row, title: title, completion: done)
            }
            tile.onRenameEnd = { [weak self] in
                guard let self, self.renamingID == id else { return }
                self.renamingID = nil; self.notifyAutoArchiveReady()
            }
        }
    }

    func commitRename(row: Row, title: String, completion: @escaping (Bool) -> Void) {
        if row.kind == .folder && title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { completion(false); return }
        performEdit(.rename(id: row.id, title: title, folder: row.kind == .folder), completion: completion)
    }

    func deleteFolder(_ row: Row) {
        let remove: (Bool) -> Void = { [weak self] confirmed in
            if confirmed { self?.performEdit(.deleteFolder(id: row.id)) }
        }
        if row.folderHasTabs { confirmFolderDeletion?(row, remove) }
        else { remove(true) }
    }
}

@MainActor
extension SidebarView: NSPopoverDelegate {
    public func popoverWillClose(_ notification: Notification) { dockLookEditor?.dismiss(); dockLookEditor = nil }
}

// The check seam (U25b part 2): what a row shows, without making the row view public.
public struct SidebarRowCheckInfo: Sendable {
    public let id: String
    public let kind: RowKind
    public let unloaded: Bool
    public let loading: Bool
    public let audioLabel: String?
    public let closeLabel: String?
    public let closeCaps: [String]?
    public let unreadDot: Bool
    public let iconDescription: String?
    public let opacity: Double
    public let frame: NSRect
}

extension SidebarView {
    public var rowCheckIds: [String] { Array(rowViews.keys) }
    public func pressRowAudioForCheck(id: String) { rowViews[id]?.pressAudioForCheck() }

    public func favoriteTileMarksForCheck(id: String) -> (favicon: Bool, audio: Bool, unread: Bool)? {
        guard let tile = favoriteTiles[id] else { return nil }
        return (!tile.faviconView.isHidden, !tile.audioMark.isHidden, !tile.unreadDot.isHidden)
    }

    public func rowCheckInfo(id: String) -> SidebarRowCheckInfo? {
        guard let view = rowViews[id] else { return nil }
        let icon = view.subviews.compactMap { $0 as? NSImageView }.first
        let label = view.closeButton.accessibilityLabel()
        return SidebarRowCheckInfo(id: id, kind: view.row.kind, unloaded: view.row.unloaded, loading: view.loadingVisible, audioLabel: view.audioLabel,
            // The configured label, shown or not: the button only appears on hover, and a VM
            // check cannot move the pointer reliably (the hover look is covered in swift test).
            closeLabel: label, closeCaps: view.closeShortcutCaps,
            unreadDot: view.unreadDotVisible, iconDescription: icon?.image?.accessibilityDescription,
            opacity: Double(icon?.alphaValue ?? 1),
            frame: convert(view.bounds, from: view))
    }

    public var noTabsRowsForCheck: [(id: String, parent: String, frame: NSRect, text: NSRect, height: CGFloat,
                                    fontSize: CGFloat, lineHeight: CGFloat, cellHeight: CGFloat)] {
        noTabsRows.map { id, view in
            view.layoutSubtreeIfNeeded()
            // Dragging works in the sidebar’s flipped coordinates (SidebarDrag.dragRect).
            let row = dragRect(view)
            let text = convert(view.textFrameInRow, from: view)
            return (id, view.parentIDForCheck, row,
                    CGRect(x: text.minX, y: bounds.height - text.maxY, width: text.width, height: text.height),
                    view.frame.height, view.textFontSize, view.textLineHeight, view.textCellHeight)
        }
    }

    public var todayDividerForCheck: (frame: NSRect, line: NSRect, clear: NSRect)? {
        guard todayDivider.superview != nil else { return nil }
        todayDivider.layoutSubtreeIfNeeded()
        let frames = todayDivider.checkFrames
        guard let line = frames["line"], let clear = frames["clear"] else { return nil }
        return (convert(todayDivider.bounds, from: todayDivider),
                convert(line, from: todayDivider), convert(clear, from: todayDivider))
    }

    public var newTabRowForCheck: NSRect? {
        guard newTabRow.superview != nil, !newTabRow.isHidden else { return nil }
        return convert(newTabRow.bounds, from: newTabRow)
    }

    /// p4checks: the New Tab row's own press (the pointer's down and up on it).
    public func pressNewTabRowForCheck() -> Bool {
        guard newTabRow.superview != nil, !newTabRow.isHidden, newTabRow.window != nil else { return false }
        let point = newTabRow.convert(NSPoint(x: newTabRow.bounds.midX, y: newTabRow.bounds.midY), to: nil)
        guard let down = NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [],
                                            timestamp: ProcessInfo.processInfo.systemUptime,
                                            windowNumber: newTabRow.window?.windowNumber ?? 0, context: nil,
                                            eventNumber: 0, clickCount: 1, pressure: 1),
              let up = NSEvent.mouseEvent(with: .leftMouseUp, location: point, modifierFlags: [],
                                          timestamp: ProcessInfo.processInfo.systemUptime,
                                          windowNumber: newTabRow.window?.windowNumber ?? 0, context: nil,
                                          eventNumber: 0, clickCount: 1, pressure: 0) else { return false }
        newTabRow.mouseDown(with: down)
        newTabRow.mouseUp(with: up)
        return true
    }

    /// One Today row's frame in the sidebar's own coordinates, so `settings-appearance` can see
    /// the rows close up when the New Tab row goes (its 41 pt, T4).
    public func checkRowFrame(_ id: String) -> NSRect? {
        guard let view = rowViews[id] else { return nil }
        return dragRect(view)
    }

    public func pressClearToday(trace: (String) -> Void) -> Bool {
        guard todayDivider.superview != nil,
              let button = SidebarNoTabsRowSelf.find(todayDivider, SidebarClearButton.self) else {
            trace("clear-press target=missing dividerAttached=\(todayDivider.superview != nil)")
            return false
        }
        func state(_ stage: String) {
            trace("clear-press stage=\(stage) target=\(ObjectIdentifier(button)) enabled=\(button.isEnabled) hidden=\(button.isHiddenOrHasHiddenAncestor) frame=\(button.convert(button.bounds, to: nil)) visible=\(button.visibleRect) window=\(button.window?.windowNumber ?? -1) key=\(NSApp.keyWindow?.windowNumber ?? -1) sheet=\(button.window?.attachedSheet?.windowNumber ?? -1) modal=\(NSApp.modalWindow?.windowNumber ?? -1) action=\(button.action.map(NSStringFromSelector) ?? "nil") callback=\(button.onPress != nil) handler=\(onClearToday != nil) presses=\(button.checkPressCount)")
        }
        state("before")
        button.performClick(nil)
        state("after")
        return true
    }

    public var closeCapsForCheck: [String]? { selectedID.flatMap { rowViews[$0] }?.closeShortcutCaps }
    /// The caps the close_tab binding gives every row, to compare against the current row's.
    public var closeBindingCapsForCheck: [String] { closeCaps }
}

private enum SidebarNoTabsRowSelf {
    static func find<T: NSView>(_ view: NSView, _ type: T.Type) -> T? {
        if let match = view as? T { return match }
        for child in view.subviews { if let match = find(child, type) { return match } }
        return nil
    }
}

// The check seam for a drop: the resolver's answer as plain values, so the check does not
// reach into the drag types.
public struct SidebarDropCheck: Sendable {
    public let kind: String
    public let container: String?
    public let index: Int?
}

extension SidebarView {
    // U25d's check seams: the segment menu a right-click shows for a pane, the item it would run,
    // and the drag's own press/move/release with window points — the same calls the pointer makes,
    // so the check tests the rule rather than a copy of it.
    public func paneMenuForCheck(paneID: String) -> NSMenu? {
        guard let space = snapshotSpace,
              let row = (space.pinned + space.today).first(where: { $0.kind == .split && paneRows(of: $0.id).contains { $0.id == paneID } }),
              let pane = paneRows(of: row.id).first(where: { $0.id == paneID }) else { return nil }
        return splitMenu(row: row, pane: pane)
    }

    @discardableResult
    public func runPaneMenuItemForCheck(paneID: String, titled title: String) -> Bool {
        guard let menu = paneMenuForCheck(paneID: paneID),
              let item = menu.items.first(where: { $0.title == title }), item.isEnabled,
              let action = item.action else { return false }
        return NSApp.sendAction(action, to: item.target, from: item)
    }

    // P5d: the menu a right-click on a tab row shows — the same today/pinned menus the row's own
    // menuProvider builds, so the check reads the item the pointer would.
    public func tabMenuForCheck(id: String) -> NSMenu? {
        guard let space = snapshotSpace,
              let row = (space.today + space.pinned).first(where: { $0.id == id && $0.kind == .tab }) else { return nil }
        return space.pinned.contains { $0.id == id } ? pinnedMenu(row: row) : todayMenu(row: row)
    }

    @discardableResult
    public func runTabMenuItemForCheck(id: String, titled title: String) -> Bool {
        guard let menu = tabMenuForCheck(id: id),
              let item = menu.items.first(where: { $0.title == title }), item.isEnabled,
              let action = item.action else { return false }
        return NSApp.sendAction(action, to: item.target, from: item)
    }

    public func rowFrameForCheck(_ id: String) -> NSRect? {
        guard let view = rowViews[id], view.superview != nil else { return nil }
        layoutSubtreeIfNeeded()
        // Window coordinates: the drag seams take the pointer's own `locationInWindow`.
        return view.convert(view.bounds, to: nil)
    }

    @discardableResult
    public func beginDragForCheck(id: String, at windowPoint: NSPoint) -> Bool {
        guard let view = rowViews[id] else { return false }
        pressDrag(row: view.row, view: view, windowPoint: windowPoint)
        return drag != nil
    }

    public func moveDragForCheck(to windowPoint: NSPoint) {
        moveDrag(to: dragPoint(windowPoint))
    }

    @discardableResult
    public func releaseDragForCheck(at windowPoint: NSPoint) -> Bool {
        releaseDrag(at: dragPoint(windowPoint))
    }

    public var dragStateForCheck: (active: Bool, settling: Bool, drop: String) {
        let drop: String
        switch dropTarget {
        case .refused: drop = "refused"
        case .split: drop = "split"
        case .insert: drop = "insert"
        case .folder: drop = "folder"
        case .favorites: drop = "favorites"
        case .dock: drop = "dock"
        }
        return (drag?.active ?? false, dragSettling, drop)
    }
}

extension SidebarView {
    public func resolveDropForCheck(position: CGPoint, draggedID: String) -> SidebarDropCheck? {
        guard let space = snapshotSpace,
              let dragged = (space.today + space.pinned + space.favorites).first(where: { $0.id == draggedID }),
              let geometry = dragGeometry() else { return nil }
        switch sidebarLanding(at: position, geometry: geometry, dragged: dragged) {
        case .refused: return SidebarDropCheck(kind: "refused", container: nil, index: nil)
        case let .insert(container, index, _, _): return SidebarDropCheck(kind: "insert", container: container, index: index)
        case let .folder(id): return SidebarDropCheck(kind: "folder", container: id, index: nil)
        case let .favorites(container, index): return SidebarDropCheck(kind: "favorites", container: container, index: index)
        case let .dock(_, container, index): return SidebarDropCheck(kind: "dock", container: container, index: index)
        case .split: return SidebarDropCheck(kind: "split", container: nil, index: nil)
        }
    }
}

extension SidebarView {
    /// The action the hover button runs for a row, without a pointer: the check calls the
    /// same rule and callbacks the button would (the button itself is hover-only).
    @discardableResult
    public func pressRowCloseForCheck(id: String) -> RowCloseAction? {
        guard let target = closeTarget(for: id) else { return nil }
        if target.action == .archive { onArchive?(target.id) } else { onClose?(target.id) }
        return target.action
    }

    /// What closeSelectedTab checks before it runs ⌘W's action, so a check can tell a
    /// blocked window (no page command allowed) from a missing archive.
    public var closeSelectedReadyForCheck: (allowed: Bool, selected: String?) {
        (pageCommandsAllowed, selectedID)
    }
}
