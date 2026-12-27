import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

@MainActor
final class PeekController {
    private final class Preview {
        let page: any ARPeekAPI
        var closing = false
        var focusOnFirstPaint = false
        var openingAnimation: Bool?

        init(_ page: any ARPeekAPI) { self.page = page }
    }

    private weak var runtime: Runtime?
    private let card = PeekCard(frame: .zero)
    private var previews = PeekModel<Preview>()
    private var presented: Preview?
    private var keyMonitor: Any?
    private var preferencesObserver: NSObjectProtocol?
    private weak var obscuredPage: NSView?
    private var wasAccessibilityHidden = false
    private var wasAccessibilityElement = false

    init(runtime: Runtime) {
        self.runtime = runtime
        card.bar.onDismiss = { [weak self] in self?.dismiss() }
        card.bar.onPromote = { [weak self] in self?.promote() }
    }

    func connect(_ adapter: EngineAdapter) {
        adapter.allowsAutomaticPeek = { [weak self] tab in
            guard let item = tab.itemId else { return false }
            return self?.pinnedOrFavorite(item) == true
        }
        adapter.onPeekRoute = { [weak self] tab, activation, crossSite, destination in
            self?.route(tab: tab, activation: activation, crossSite: crossSite, destination: destination) ?? .unhandled
        }
        adapter.onRetainPeek = { [weak self] page, source in self?.retain(page, source: source) ?? false }
        adapter.onTakeFocusFromPeek = { [weak self] page, reverse in
            guard let self, let current = self.presented, current.page === page,
                  self.canTraverse(current), self.card.bar.moveFocus(from: nil, reverse: reverse) else { return false }
            current.focusOnFirstPaint = false
            return true
        }
        adapter.onPeekStateChanged = { [weak self] in self?.refresh() }
        if preferencesObserver == nil {
            preferencesObserver = NotificationCenter.default.addObserver(
                forName: UserDefaults.didChangeNotification, object: UserDefaults.standard, queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated { self?.refreshPreferences() }
            }
        }
    }

    func refreshPreferences() {
        guard let host = runtime?.host,
              (host as AnyObject).responds(to: #selector(ARWindowHostAPI.refreshPeekPreferences)) else { return }
        host.refreshPeekPreferences()
    }

    private func pinnedOrFavorite(_ item: String) -> Bool {
        guard let snapshot = runtime?.snapshot,
              let shown = snapshot.spaces.first(where: { $0.id == snapshot.shownSpaceId }) else { return false }
        let rows = shown.pinned + shown.favorites
        let owner = splitOwner(item, rows: rows)
        return rows.contains { $0.id == owner }
    }

    private func route(tab: any ARTabAPI, activation: ARPeekActivation, crossSite: Bool, destination: String) -> ARPeekRouting {
        guard let runtime, runtime.hasUsableHost, let item = tab.itemId, runtime.host?.activeItemId() == item else {
            return .unhandled
        }
        let gesture: PeekActivation
        switch activation {
        case .primaryClick: gesture = .primaryClick
        case .shiftClick: gesture = .shiftClick
        case .contextMenu: gesture = .contextMenu
        @unknown default: return .unhandled
        }
        switch PeekRoute.link(activation: gesture, pinnedOrFavorite: pinnedOrFavorite(item), crossSite: crossSite,
                              shiftEnabled: PeekLinkPreferences.enabled(PeekLinkPreferences.shiftClick),
                              automaticEnabled: PeekLinkPreferences.enabled(PeekLinkPreferences.automatic),
                              privateWindow: runtime.isPrivateWindow) {
        case .chromium: return .unhandled
        case .preview(let recordHistory):
            if gesture != .contextMenu, PeekMeeting.matches(destination) { return .foregroundTab }
            return recordHistory ? .regular : .privateBrowsing
        }
    }

    private func retain(_ page: any ARPeekAPI, source: any ARTabAPI) -> Bool {
        guard let item = source.itemId, runtime?.hasUsableHost == true,
              runtime?.host?.activeItemId() == item else { return false }
        previews.discard { !$0.page.sourceValid }
        let preview = Preview(page)
        guard previews.retain(preview, for: item) else { return false }
        refresh()
        let origin: NSPoint?
        if let event = NSApp.currentEvent, event.type == .leftMouseUp, event.window === card.window,
           ProcessInfo.processInfo.systemUptime - event.timestamp < 0.2 {
            origin = card.convert(event.locationInWindow, from: nil)
        } else {
            origin = nil
        }
        card.animateOpen(at: origin)
        if presented === preview {
            preview.openingAnimation = card.checkOpeningAnimation
        }
        return true
    }

    func refresh() {
        guard let runtime else { return }
        previews.discard { !$0.page.sourceValid }
        let next = previews.preview(for: runtime.hasUsableHost ? runtime.host?.activeItemId() : nil)
        if next === presented {
            card.display(next?.page)
            if let next, next.focusOnFirstPaint, next.page.readyForFocus {
                next.focusOnFirstPaint = false
                if card.closeHasFocus { next.page.focus() }
            }
            return
        }
        presented?.page.setPresented(false)
        obscuredPage?.setAccessibilityHidden(wasAccessibilityHidden)
        obscuredPage?.setAccessibilityElement(wasAccessibilityElement)
        obscuredPage = nil
        presented = next
        card.display(next?.page)
        let root = CommandLine.arguments.contains("--ararat-compositor=c2") ? runtime.host?.window().contentView : nil
        runtime.container?.setPageOverlay(next == nil ? nil : card, in: root)
        if let next {
            if let source = runtime.container?.pageCard {
                obscuredPage = source
                wasAccessibilityHidden = source.isAccessibilityHidden()
                wasAccessibilityElement = source.isAccessibilityElement()
                source.setAccessibilityElement(true)
                source.setAccessibilityHidden(true)
            }
            card.layoutSubtreeIfNeeded()
            next.page.setPresented(true)
            if runtime.host?.window().isKeyWindow == true {
                if next.page.readyForFocus { next.page.focus() }
                else { next.focusOnFirstPaint = card.focusCloseForLoading() }
            }
            if keyMonitor == nil {
                keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                    self?.handle(event) == true ? nil : event
                }
            }
        } else {
            removeKeyMonitor()
        }
    }

    func clear() {
        previews.discard { _ in true }
        refresh()
    }

    var checkPresented: (any ARPeekAPI)? { presented?.page }
    var checkOverlay: NSView { card }
    var checkClosing: Bool { presented?.closing == true }
    var checkPromoting: Bool { presented.map { previews.isPromoting($0) } == true }
    var checkShowsHint: Bool { card.checkShowsHint }
    var checkOpeningAnimation: Bool? { presented?.openingAnimation }
    var checkOpenAsTabButton: NSButton { card.checkOpenAsTabButton }

    func useReducedOpeningMotionForCheck() { card.reduceOpeningMotion = { true } }

    var isPresented: Bool { presented != nil }

    func performWorkspaceCommand(_ command: String) -> Bool {
        guard let page = presented?.page else { return false }
        switch command {
        case "close_tab": dismiss()
        case "copy_link":
            guard let view = page.view, let responder = view.window?.firstResponder as? NSView,
                  responder === view || responder.isDescendant(of: view) else { return false }
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(page.url, forType: .string)
            runtime?.container?.showLinkCopied()
        default: return false
        }
        return true
    }

    private func removeKeyMonitor() {
        if let keyMonitor {
            NSEvent.removeMonitor(keyMonitor)
            self.keyMonitor = nil
        }
    }

    deinit {
        if let keyMonitor { NSEvent.removeMonitor(keyMonitor) }
        if let preferencesObserver { NotificationCenter.default.removeObserver(preferencesObserver) }
    }

    private var keyboardWindow: NSWindow? {
        guard let runtime, let window = runtime.host?.window(), window.isKeyWindow,
              window.attachedSheet == nil, NSApp.modalWindow == nil, runtime.commandPresenter == nil,
              runtime.container?.findBar.isHidden != false else { return nil }
        return window
    }

    private func canTraverse(_ preview: Preview) -> Bool {
        guard runtime?.hasUsableHost == true, let window = keyboardWindow, card.window === window,
              let view = preview.page.view, view.window === window, view.isDescendant(of: card),
              !view.isHiddenOrHasHiddenAncestor else { return false }
        return !preview.closing && !previews.isPromoting(preview) && !preview.page.failed
    }

    private func handle(_ event: NSEvent) -> Bool {
        guard let window = keyboardWindow, window === event.window,
              (window.firstResponder as? any NSTextInputClient)?.hasMarkedText() != true,
              let presented, !presented.page.hasModalDialog else { return false }
        if event.keyCode == 48, canTraverse(presented),
           card.bar.handleTab(event, focusPage: presented.page.focusPage(reverse:)) {
            presented.focusOnFirstPaint = false
            return true
        }
        let modifiers = event.modifierFlags.intersection([.command, .shift, .control, .option])
        if event.keyCode == 53, modifiers.isEmpty { dismiss(); return true }
        if modifiers == .command {
            if event.charactersIgnoringModifiers == "o" { promote(); return true }
            if event.charactersIgnoringModifiers == "w" { dismiss(); return true }
        }
        return false
    }

    func dismiss() {
        guard let runtime, let item = runtime.host?.activeItemId(),
              let preview = presented, !preview.closing, !preview.page.hasModalDialog,
              !previews.isPromoting(preview) else { return }
        preview.closing = true
        preview.page.requestClose { [weak self, weak runtime, weak preview] accepted in
            guard let self, let runtime, let preview else { return }
            guard accepted else { preview.closing = false; return }
            @MainActor func finish() {
                preview.closing = false
                let window = runtime.host?.window()
                let restore = self.presented === preview && window?.isKeyWindow == true &&
                    (window.map { self.card.containsFocus(in: $0) || $0.firstResponder === $0 } ?? false)
                guard self.previews.dismiss(from: item, preview: preview) else { return }
                self.refresh()
                if restore, runtime.host?.activeItemId() == item { preview.page.restoreSourceFocus() }
            }
            if self.presented === preview { self.card.animateDismissal(completion: finish) } else { finish() }
        }
    }

    func promote() {
        guard let runtime, let workspace = runtime.workspace, let item = runtime.host?.activeItemId(),
              let engine = runtime.adapter,
              let space = runtime.snapshot.shownSpaceId, let current = presented, !current.closing,
              !current.page.url.isEmpty, let preview = previews.beginPromotion(from: item) else { return }
        let generation = runtime.selectionGeneration
        engine.beginTabHandoff()
        engine.invalidateSelection()
        let live = preview.page.liveId
        workspace.createTab(url: preview.page.url, expectedSpace: space) { [weak self, weak runtime, weak preview] result in
            guard case .success(let change) = result, let row = change.id else {
                if let preview { self?.previews.finishPromotion(preview, from: item, inserted: false) }
                if case .failure(let error) = result, !(error is CancellationError) { runtime?.report(error) }
                engine.endTabHandoff()
                return
            }
            let inserted: Bool
            if let self, let preview {
                inserted = runtime?.hasUsableHost == true && runtime?.selectionGeneration == generation &&
                    self.previews.canPromote(preview, from: item, activeSource: runtime?.host?.activeItemId()) &&
                    preview.page.promote(toItem: row)
                self.previews.finishPromotion(preview, from: item, inserted: inserted)
            } else {
                inserted = false
            }
            if inserted {
                engine.awaitTabHandoff(item: row, live: live)
                self?.refresh()
            } else {
                workspace.discardProvisionalTab(id: row) { result in
                    if case .failure(let error) = result { runtime?.report(error) }
                    engine.endTabHandoff()
                }
            }
        }
    }
}
