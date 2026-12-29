import AppKit
import AraratKit
import SwiftUI

/// One rail pane as the check reads it: the id the check names (`--ararat-screen=settings-<id>`)
/// and the title the rail and the header draw.
public struct SettingsRailPaneInfo: Sendable {
    public let id: String
    public let title: String
}

/// What a settings screen check reads from the running window. The VM's accessibility tree is
/// empty in process (as `SidebarChecks.swift` says), so the probe finds the views by the
/// identifiers `SettingsMarker` sets and reports frames, the model's state and pixels; the check
/// in the app drives it through the same functions the window's own controls call.
@MainActor
public final class SettingsCheckProbe: NSObject {
    private let controller: SettingsWindowController
    private let window: NSWindow

    init(controller: SettingsWindowController, window: NSWindow) {
        self.controller = controller
        self.window = window
        super.init()
    }

    public var model: SettingsModel { controller.model }
    public var aboutUpdater: (any SettingsUpdater)? {
        get { model.aboutUpdater }
        set {
            model.aboutUpdater = newValue
            layout()
            window.displayIfNeeded()
            CATransaction.flush()
        }
    }
    public var windowFrame: NSRect { window.frame }
    public var isVisible: Bool { window.isVisible }
    public var isKey: Bool { window.isKeyWindow }

    /// Lays the tree out before a frame read: SwiftUI updates a frame on the next layout pass.
    public func layout() { window.contentView?.layoutSubtreeIfNeeded() }

    public var title: String { model.title }
    public var subtitle: String { model.subtitle }
    public var paneID: String { model.page.paneID.rawValue }
    public var railPanes: [SettingsRailPaneInfo] {
        SettingsRegistry.built.map { SettingsRailPaneInfo(id: $0.id.rawValue, title: $0.title) }
    }

    public var query: String { model.query }
    public func setQuery(_ query: String) { model.query = query }
    public var resultTitles: [String] { model.results.map { model.resultTitle($0) } }
    public var groupPaneIDs: [String] { model.resultGroups.map { $0.pane.id.rawValue } }
    public var groupRowCounts: [Int] { model.resultGroups.map { $0.rows.count } }
    public var noResults: Bool { model.results.isEmpty }
    public var passwordsLocked: Bool { model.passwords.page == .list && model.passwords.state == .locked }
    public var passwordsAuthenticationPending: Bool { model.passwords.busy }
    public var passwordsAuthenticationFailed: Bool { model.passwords.error != nil }
    public var passwordIsRevealed: Bool { model.passwords.showingPassword }
    public var passwordDiscardConfirmation: Bool { model.passwords.confirmDiscardPassword }

    public func editRevealedPasswordForCheck() {
        let passwords = model.passwords
        guard passwords.showingPassword else { return }
        passwords.revealed.objectValue = "fixture-discard-edit" as NSString
        passwords.passwordDidChange()
    }

    public var passwordDraftUsername: String {
        get { model.passwords.username }
        set { model.passwords.username = newValue }
    }

    public func pressSettingsBack() -> Bool {
        guard let frame = toolbarItems["navigation"] else { return false }
        return Self.clickWindowPoint(NSPoint(x: frame.minX + frame.width / 4, y: frame.midY), delivery: .queued, in: window)
    }

    public func passwordDiscardButtons() -> (keep: NSButton, discard: NSButton)? {
        guard let sheet = window.attachedSheet, sheet.isVisible, let content = sheet.contentView else { return nil }
        let visible = views(content).filter { !$0.isHiddenOrHasHiddenAncestor && !$0.visibleRect.isEmpty }
        let buttons = visible.compactMap { $0 as? NSButton }.filter(\.isEnabled)
        guard visible.contains(where: { ($0 as? NSTextField)?.stringValue == "Discard changes?" }),
              let keep = buttons.first(where: { $0.title == "Keep Editing" }),
              let discard = buttons.first(where: { $0.title == "Discard" }) else { return nil }
        return (keep, discard)
    }

    public func togglePasswordRevealForCheck() { model.passwords.toggleReveal() }
    public func discardPasswordEditForCheck() { model.passwords.discardPasswordEdit() }
    public var passwordWebsites: [String]? {
        let passwords = model.passwords
        guard passwords.page == .list, passwords.state == .ready else { return nil }
        return passwords.filtered.map(\.website)
    }

    public func refreshPasswordPreferences() { model.passwords.objectWillChange.send() }
    public func unlockPasswords() { model.passwords.unlock() }
    public func lockPasswordsForCheck() { model.passwords.lock() }
    public func searchPasswords(_ query: String) { model.passwords.query = query }

    public func revealPassword(for website: String) {
        let passwords = model.passwords
        guard let row = passwords.filtered.first(where: { $0.website == website }) else { return }
        passwords.detail(row)
        passwords.toggleReveal()
    }

    public func isShowingRevealedPassword(for website: String, matching fixture: String) -> Bool {
        let passwords = model.passwords
        return passwords.page == .detail && passwords.selected?.website == website && passwords.showingPassword
            && (passwords.revealed.objectValue as? NSString)?.isEqual(to: fixture) == true
    }
    public var selectedIndex: Int { model.searchIndex }
    public var selectedResultTitle: String? { model.selectedResult.map { model.resultTitle($0) } }
    public var selectedResultID: String? { model.selectedResult?.id }
    /// The page the selected result opens: its own registry page (a space page for a space row),
    /// so a check asserts the navigation against the result it chose, not a fixed pane name.
    public var selectedResultPageID: String? { model.selectedResult.map { $0.pane.searchKey } }
    public var selectedResultMarker: String? { model.selectedResult.map { SettingsModel.resultMarker($0) } }
    public var highlightedRowID: String? { model.highlighted }
    public var highlightedMarker: String? { model.highlighted.map { SettingsModel.rowMarker($0) } }
    public var historyIndex: Int { model.historyIndex }
    public var airTrafficRules: [Rule] { model.airTraffic.routing?.rules ?? [] }
    public var airTrafficAccessibilityTree: [String] { accessibilityDump() }

    @ViewBuilder private static func emptyField(_ label: String) -> some View {
        switch label {
        case "Profile name", "Space name":
            SettingsNameField(label: label, text: .constant(""))
        case "8-digit code", "24-word recovery phrase":
            SettingsInput(label: label, text: .constant(""), secure: true)
        case "Space icon", "URL", "https://…":
            SettingsInput(label: label, text: .constant("")).textFieldStyle(.roundedBorder)
        default:
            SettingsInput(label: label, text: .constant(""))
        }
    }

    package static func emptyInput(_ label: String) -> NSView {
        NSHostingView(rootView: emptyField(label).labelsHidden().frame(width: 220).padding().background(SettingsColor.card))
    }

    func airTrafficFields(inMarkersBeginningWith prefix: String = "atc-url-") -> [NSTextField] {
        guard let content else { return [] }
        let fields = views(content).compactMap { $0 as? NSTextField }.filter(\.isEditable)
        return markers(prefix: prefix).compactMap { marker in
            fields.first { field in
                let frame = topDown(field.convert(field.bounds, to: content), in: content)
                return marker.frame.contains(NSPoint(x: frame.midX, y: frame.midY))
            }
        }
    }

    public func focusAirTrafficURL() -> Bool {
        guard let field = airTrafficFields().last else { return false }
        return window.makeFirstResponder(field)
    }

    public var airTrafficURLText: String? {
        airTrafficFields().last?.stringValue
    }

    static func airTrafficHitDiagnostics(content: NSView, marker: NSView, windowPoint: NSPoint) -> [String: Any] {
        let hitPoint = content.superview?.convert(windowPoint, from: nil) ?? windowPoint
        let hit = content.hitTest(hitPoint)
        func descendants(_ view: NSView) -> [NSView] { [view] + view.subviews.flatMap(descendants) }
        let popups = descendants(content).filter {
            ($0 is NSPopUpButton || $0.accessibilityRole() == .popUpButton) &&
                $0.convert($0.bounds, to: content).intersects(marker.convert(marker.bounds, to: content))
        }
        let scroll = marker.enclosingScrollView
        var ancestors: [String] = []
        var ancestor = hit
        while let view = ancestor {
            ancestors.append(NSStringFromClass(type(of: view)))
            ancestor = view.superview
        }
        return [
            "window_point": ["x": windowPoint.x, "y": windowPoint.y],
            "hit_class": hit.map { NSStringFromClass(type(of: $0)) } ?? "nil",
            "hit_ancestors": ancestors,
            "popup_classes": popups.map { NSStringFromClass(type(of: $0)) },
            "hit_is_popup_or_descendant": popups.isEmpty ? NSNull() : popups.contains { popup in
                hit.map { $0 === popup || $0.isDescendant(of: popup) } ?? false
            } as Any,
            "scroll_offset": scroll.map { ["x": $0.contentView.bounds.minX, "y": $0.contentView.bounds.minY] } as Any? ?? NSNull()
        ]
    }

    public func pressMarker(_ markerID: String, within document: NSView? = nil, eventNumber: Int? = nil,
                            trace: ([String: Any]) -> Void) -> Bool {
        // Why not AXPress: SwiftUI's in-process accessibility children are empty in the VM.
        guard let content, let markerView = views(content).first(where: { $0.identifier?.rawValue == markerID }),
              let rect = marker(markerID), rect.width > 0, rect.height > 0,
              let point = windowPoint(topDown: rect),
              let screen = window.screen else { return false }
        let screenPoint = window.convertPoint(toScreen: point)
        let location = CGPoint(x: screenPoint.x, y: (NSScreen.screens.first?.frame.maxY ?? screen.frame.maxY) - screenPoint.y)
        var diagnostics = Self.airTrafficHitDiagnostics(content: content, marker: markerView, windowPoint: point)
        diagnostics["marker"] = markerID
        diagnostics["marker_frame"] = ["x": rect.minX, "y": rect.minY, "width": rect.width, "height": rect.height]
        diagnostics["screen_point"] = ["x": screenPoint.x, "y": screenPoint.y]
        diagnostics["posted_point"] = ["x": location.x, "y": location.y]
        diagnostics["detail_scroll_offset"] = detailScrollOffset as Any? ?? NSNull()
        trace(diagnostics)
        if let document {
            let hit = content.hitTest(content.superview?.convert(point, from: nil) ?? point)
            guard window.isKeyWindow, markerView.isDescendant(of: document),
                  hit === document || hit?.isDescendant(of: document) == true else { return false }
        }
        return Self.postMouseClick(at: location, eventNumber: eventNumber)
    }

    public static func postMouseClick(at location: CGPoint, eventNumber: Int?) -> Bool {
        guard let down = CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: location, mouseButton: .left),
              let up = CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: location, mouseButton: .left) else { return false }
        down.setIntegerValueField(.mouseEventClickState, value: 1)
        up.setIntegerValueField(.mouseEventClickState, value: 1)
        if let eventNumber {
            down.setIntegerValueField(.mouseEventNumber, value: Int64(eventNumber))
            up.setIntegerValueField(.mouseEventNumber, value: Int64(eventNumber))
        }
        down.post(tap: .cghidEventTap)
        up.post(tap: .cghidEventTap)
        return true
    }

    public var canGoBack: Bool { model.historyIndex > 0 }
    public var spaceIDs: [String] { model.snapshot.spaces.map(\.id) }
    public func searchKey(_ key: SettingsSearchKey) -> Bool { model.handleSearchKey(key) }
    public func clickSelectedSearchResult() -> Bool {
        guard let id = selectedResultMarker, let rect = marker(id), let point = windowPoint(topDown: rect) else { return false }
        return Self.clickWindowPoint(point, delivery: .queued, in: window)
    }

    // MARK: U27c, the Spaces pane's scroll direction

    public var spaceScrollDirection: SpaceScrollDirection { model.spaceScrollDirection }
    public var spaceScrollDirectionLabel: String { model.spaceScrollDirectionLabel }
    public func setSpaceScrollDirection(_ value: SpaceScrollDirection) { model.setSpaceScrollDirection(value) }
    /// The Spaces pane itself, so the check can return to it after pushing a space page.
    public func openSpacesPane() { model.navigate(.spaces) }
    public func openProfilesPane() { model.navigate(.profiles) }
    public var profiles: [WorkspaceProfile] { model.snapshot.profiles }
    public func renderedProfileLabel(_ directory: String) -> String? {
        guard let heading = profileMarker("profile-card-" + directory + "-heading"), !heading.frame.isEmpty else { return nil }
        return heading.text
    }
    public var profileDeletionState: SettingsProfileDeletionState { model.profileDeletionState }

    public func profileDeleteEnabled(_ directory: String) -> Bool? {
        guard let control = profileMarker("profile-delete-" + directory), !control.frame.isEmpty else { return nil }
        return control.enabled
    }

    private func profileMarkerView(_ id: String, in content: NSView) -> SettingsMarkerView? {
        views(content).compactMap { $0 as? SettingsMarkerView }.first {
            $0.identifier?.rawValue == id && !$0.isHiddenOrHasHiddenAncestor
        }
    }

    public func profileMarker(_ id: String, in sheet: NSWindow? = nil) -> (frame: NSRect, enabled: Bool, text: String?)? {
        guard let content = (sheet ?? window).contentView,
              let view = profileMarkerView(id, in: content) else { return nil }
        return (topDown(view.convert(view.bounds, to: content), in: content), view.isEnabled, view.text)
    }

    public func railDocumentView(for titleMarker: String) -> NSView? {
        guard let content, let title = profileMarkerView(titleMarker, in: content),
              let document = title.enclosingScrollView?.documentView,
              title.isDescendant(of: document) else { return nil }
        return document
    }

    public func profileControlPoint(_ id: String, in sheet: NSWindow? = nil) -> NSPoint? {
        let target = sheet ?? window
        guard target.isKeyWindow, let content = target.contentView,
              let view = profileMarkerView(id, in: content), view.isEnabled, !view.bounds.isEmpty else { return nil }
        if sheet == nil, let scroll = detailScrollView, view.isDescendant(of: scroll.contentView) {
            let row = topDown(view.convert(view.bounds, to: content), in: content)
            let visible = topDown(scroll.contentView.convert(scroll.contentView.bounds, to: content), in: content)
            if !visible.contains(NSPoint(x: row.midX, y: row.midY)) {
                scrollDetail(to: scroll.contentView.bounds.minY + row.midY - visible.midY)
                layout()
                return nil
            }
        }
        let center = NSPoint(x: view.bounds.midX, y: view.bounds.midY)
        guard view.visibleRect.contains(center) else { return nil }
        return view.convert(center, to: nil)
    }

    public func searchEngines(profile: String) -> [SettingsSearchEngine]? { model.profileSearchEngines[profile] }
    public func setDefaultSearchEngine(profile: String, id: String) { model.setDefaultSearchEngine(id, profile: profile) }

    // MARK: U27d, the Appearance pane

    /// The two switches, and the Look row's page push, so the check drives the same setters the
    /// pane's bindings call.
    public var newTabRowShown: Bool { model.newTabRowShown }
    public var tooltipsShown: Bool { model.tooltipsShown }
    public func setNewTabRowShown(_ value: Bool) { model.setNewTabRowShown(value) }
    public func setTooltipsShown(_ value: Bool) { model.setTooltipsShown(value) }
    public func openLook() { model.openLook() }
    /// The New Tab row's height, which the Today rows close up by when it is hidden (T4).
    public var newTabRowHeight: CGFloat { SidebarMetrics.newTabRowHeight }

    // MARK: U27k, the Appearance pane's Theme

    /// The stored theme the pane draws, and the same setter its picker calls.
    public var theme: Theme { model.theme }
    public var themeLabel: String { model.theme.label }
    public func setTheme(_ value: Theme) { model.setTheme(value) }
    /// What the app and this window resolve to. `appAppearance` is what the theme set on
    /// `NSApp.appearance` (nil for System, the Mac's own).
    public var appAppearanceName: String? { NSApp.appearance?.name.rawValue }
    public var windowAppearanceName: String { window.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua])?.rawValue ?? window.effectiveAppearance.name.rawValue }

    // MARK: U27i, the Little Window pane

    /// The pane's five stored values and the same setters its controls call.
    public var littleWindowOpenIn: LittleWindowOpenIn { model.littleWindowOpenIn }
    public var littleWindowCloseAfter: Bool { model.littleWindowCloseAfter }
    public var littleWindowRememberFrame: Bool { model.littleWindowRememberFrame }
    public var littleWindowHotKey: LittleWindowHotKey? { model.littleWindowHotKey }
    public var littleWindowHotKeyMessage: String? { model.hotKeyMessage }
    public var littleWindowHotKeyRecording: Bool { model.hotKeyRecording }
    public var littleWindowHotKeyStatus: GlobalHotKeyStatus? { model.hotKeyCenter?.status }
    public var littleWindowOpenInLabel: String { model.littleWindowOpenInLabel }
    public func setLittleWindowOpenIn(_ value: LittleWindowOpenIn) { model.setLittleWindowOpenIn(value) }
    public func setLittleWindowCloseAfter(_ value: Bool) { model.setLittleWindowCloseAfter(value) }
    public func setLittleWindowRememberFrame(_ value: Bool) { model.setLittleWindowRememberFrame(value) }
    public func startLittleWindowHotKeyRecording() { model.toggleLittleWindowHotKeyRecording() }
    public func cancelLittleWindowHotKeyRecording() { model.cancelLittleWindowHotKeyRecording() }
    public func recordLittleWindowHotKey(_ event: NSEvent) { model.handleLittleWindowHotKeyEvent(event) }
    public func openAirTraffic() { model.openAirTraffic() }
    public func openLittleWindowPane() { model.navigate(.littleWindow) }
    /// The spaces the Open-in menu offers (the shown space's profile), so the check can pick one
    /// and name it in the bar's label.
    public var littleWindowSpaceIDs: [String] { model.littleWindowSpaces.map(\.id) }
    public func littleWindowSpaceTitle(_ id: String) -> String? { model.snapshot.spaces.first { $0.id == id }?.title }
    /// The keycaps the row shows, for the check's recorder condition.
    public var littleWindowHotKeyCaps: [String] { LittleWindowHotKeyRecorder.caps(model.littleWindowHotKey) }

    // MARK: p4checks, the Shortcuts pane's recorder

    /// Presses a Shortcut row's record button through the UI, the way a person does: the Settings
    /// window's own in-process accessibility tree first (an in-process AX client needs no TCC
    /// grant), then a synthesized mouse click on the row's record face. Answers how it went, and
    /// the AX tree it walked when the accessibility pass found no button, so a report can say why.
    public func pressShortcutRecordButton(_ command: String) -> (pressed: Bool, way: String, tree: [String]) {
        let title = model.shortcuts.first { $0.command == command }?.title ?? command
        let label = "Record shortcut for \(title)"
        var tree: [String] = []
        if let root = window.contentView {
            if let button = accessibilityButton(label: label, under: root), button.accessibilityPerformPress() {
                return (true, "accessibility", [])
            }
            tree = accessibilityDump()
        }
        // The row's record face is a SwiftUI view with a layout marker; scroll it into the pane
        // and send it a real click, the way LookScreenCheck drives SwiftUI controls.
        let markerID = "content-shortcut-\(command)"
        if let scroll = detailScrollView, let content, let rect = marker(markerID) {
            let visible = topDown(scroll.convert(scroll.bounds, to: content), in: content)
            if rect.midY < visible.minY + 8 || rect.midY > visible.maxY - 8 {
                let target = scroll.contentView.bounds.minY + (rect.midY - visible.minY) - 100
                _ = scrollDetail(to: max(0, target))
                window.contentView?.layoutSubtreeIfNeeded()
            }
        }
        guard let rect = marker(markerID), let point = windowPoint(topDown: rect) else {
            return (false, "none", tree)
        }
        let hit = window.contentView.flatMap { $0.hitTest($0.convert(point, from: nil)) }
        tree.append("click marker=\(markerID) rect=\(rect) point=\(point) hit=\(hit.map { String(describing: type(of: $0)) } ?? "nil") key=\(window.isKeyWindow) visible=\(window.isVisible)")
        guard Self.clickWindowPoint(point, in: window) else { return (false, "none", tree) }
        return (true, "click-sent", tree)
    }

    public func beginShortcutRecording(_ command: String) { model.keyBindings.toggleRecording(command) }
    public func cancelShortcutRecording() { model.keyBindings.cancelRecording() }
    public func resetShortcut(_ command: String) { model.resetShortcut(command) }
    public var shortcutRecordingCommand: String? { model.keyBindings.recording?.command }
    @discardableResult
    public func recordShortcutKey(_ event: NSEvent) -> Bool {
        // The pane's own recorder view takes the event while a row records (it is the first
        // responder); the model's handler is the fallback when the view is not in the tree.
        guard let recorder = recorderView() else { return model.keyBindings.handle(event) }
        recorder.keyDown(with: event)
        return true
    }
    public var shortcutRecorderPresent: Bool { recorderView() != nil }
    public var shortcutRecorderIsFirstResponder: Bool {
        guard let recorder = recorderView() else { return false }
        return window.firstResponder === recorder
    }
    private func recorderView() -> ShortcutsRecorderView? {
        func find(_ view: NSView) -> ShortcutsRecorderView? {
            if let recorder = view as? ShortcutsRecorderView { return recorder }
            for sub in view.subviews { if let recorder = find(sub) { return recorder } }
            return nil
        }
        return window.contentView.flatMap(find)
    }

    // MARK: p4checks, the UI paths behind the recorder button

    /// The first accessibility button with this label under `element`, walking the window's own
    /// tree the way DownloadCloseCheck walks a sheet's.
    private func accessibilityButton(label: String, under element: any NSAccessibilityProtocol) -> (any NSAccessibilityProtocol)? {
        let children = NSAccessibility.unignoredChildren(from: element.accessibilityChildren() ?? [])
            .compactMap { $0 as? any NSAccessibilityProtocol }
        if let button = children.first(where: { $0.accessibilityRole() == .button && $0.accessibilityLabel() == label }) {
            return button
        }
        for child in children {
            if let found = accessibilityButton(label: label, under: child) { return found }
        }
        return nil
    }

    /// Roles and labels, four levels deep, for the report when the AX pass finds no button.
    private func accessibilityDump() -> [String] {
        guard let root = window.contentView else { return [] }
        var rows: [String] = []
        func walk(_ element: any NSAccessibilityProtocol, depth: Int) {
            guard rows.count < 80 else { return }
            let role = element.accessibilityRole()?.rawValue ?? "?"
            let label = element.accessibilityLabel() ?? ""
            rows.append(String(repeating: "  ", count: depth) + role + (label.isEmpty ? "" : " \"\(label)\""))
            guard depth < 4 else { return }
            let children = NSAccessibility.unignoredChildren(from: element.accessibilityChildren() ?? [])
                .compactMap { $0 as? any NSAccessibilityProtocol }
            for child in children { walk(child, depth: depth + 1) }
        }
        walk(root, depth: 0)
        return rows
    }

    /// A frame reported top-down in the content view as a window point.
    private func windowPoint(topDown rect: NSRect) -> NSPoint? {
        guard let content else { return nil }
        let y = content.isFlipped ? rect.midY : content.bounds.height - rect.midY
        return content.convert(NSPoint(x: rect.midX, y: y), to: nil)
    }

    public enum MouseDelivery { case queued, tracking, direct }

    /// A real mouse down and up through the window, the SwiftUI click LookScreenCheck sends.
    public static func clickWindowPoint(_ point: NSPoint, delivery: MouseDelivery = .direct, in window: NSWindow,
                                        timestamp: TimeInterval = ProcessInfo.processInfo.systemUptime, eventNumber: Int = 0) -> Bool {
        guard let down = NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [],
                                            timestamp: timestamp,
                                            windowNumber: window.windowNumber, context: nil,
                                            eventNumber: eventNumber, clickCount: 1, pressure: 1),
              let up = NSEvent.mouseEvent(with: .leftMouseUp, location: point, modifierFlags: [],
                                          timestamp: ProcessInfo.processInfo.systemUptime,
                                          windowNumber: window.windowNumber, context: nil,
                                          eventNumber: eventNumber, clickCount: 1, pressure: 0) else { return false }
        switch delivery {
        case .queued:
            // Why not send the events synchronously: a button can track until mouse-up.
            NSApp.postEvent(down, atStart: false)
            NSApp.postEvent(up, atStart: false)
        case .tracking:
            NSApp.postEvent(up, atStart: true)
            window.sendEvent(down)
        case .direct:
            window.sendEvent(down)
            window.sendEvent(up)
        }
        return true
    }
    public func shortcutKey(_ command: String) -> KeyCombination? { model.keyBindings.binding(command: command)?.key }
    public func menuKeyEquivalent(_ command: String) -> (key: String, modifiers: NSEvent.ModifierFlags)? {
        func find(in menu: NSMenu?) -> NSMenuItem? {
            for item in menu?.items ?? [] {
                if item.identifier?.rawValue == command { return item }
                if let match = find(in: item.submenu) { return match }
            }
            return nil
        }
        guard let item = find(in: NSApp.mainMenu) else { return nil }
        return (item.keyEquivalent, item.keyEquivalentModifierMask)
    }

    public func pressArcImport() -> Bool {
        guard let rect = marker(OnboardingCommandStore.commandID), let point = windowPoint(topDown: rect) else { return false }
        return Self.clickWindowPoint(point, delivery: .queued, in: window)
    }

    // MARK: p4checks, the toolbar

    public var toolbarItems: [String: NSRect] { controller.toolbarCheckItems }
    public var toolbarOwnCapsule: Bool { controller.toolbarCheckOwnCapsule }

    // MARK: U27w, the Websites pane

    /// The eight defaults the pane draws, read from the core, and the same setter its menus call.
    public var siteDefaults: SiteDefaults { model.siteDefaults }
    public func setSiteDefault(_ kind: SitePermissionKind, _ value: SitePermissionValue) { model.setSiteDefault(kind, value) }
    /// The engine is the source of the site rows: the check re-reads the list through the same
    /// call the window makes on every open.
    public func readWebsites() { model.readWebsites() }
    package var spotifyPlayback: Bool { model.spotifyPlayback }
    package func setSpotifyPlayback(_ enabled: Bool) { model.setSpotifyPlayback(enabled) }
    package func clearPlaybackData() { model.clearPlaybackData() }
    package var playbackClearFailed: Bool { model.playbackClear == .failed }
    public func refreshSiteExceptions() { model.refreshSiteExceptions() }
    public var siteRows: [SettingsSiteRow] { model.siteRows }
    public var siteProfiles: [String] { model.siteProfiles }
    public func siteSummary(_ row: SettingsSiteRow) -> String {
        SettingsModel.siteSummary(row, profiles: model.siteProfiles)
    }
    public func openSite(_ origin: String, _ profile: String) { model.openSite(origin: origin, profile: profile) }
    public func openWebsitesPane() { model.navigate(.websites) }
    @discardableResult
    public func setSitePermission(origin: String, profile: String, kind: SitePermissionKind,
                                  setting: SiteState.PermissionSetting?) -> Bool {
        model.setSitePermission(origin: origin, profile: profile, kind: kind, setting: setting)
    }
    public func resetSitePermissions(origin: String, profile: String) {
        model.resetSitePermissions(origin: origin, profile: profile)
    }
    public func clearSiteData(origin: String, profile: String, completion: (() -> Void)? = nil) {
        model.clearSiteData(origin: origin, profile: profile, completion: completion)
    }

    package func clearConfirmedSiteData(origin: String, profile: String) async -> String? {
        model.navigate(.site(origin, profile))
        let confirm = model.confirmSiteDataRemoval
        defer { model.confirmSiteDataRemoval = confirm }
        model.confirmSiteDataRemoval = { _, clear in clear() }
        await withCheckedContinuation { done in
            clearSiteData(origin: origin, profile: profile) { done.resume() }
        }
        return model.error
    }

    // MARK: U27x, the Extensions pane

    /// The chooser, its list and the same setters the pane's switch, Review…, … menu and rows call.
    public var extensionProfiles: [String] { model.extensionProfiles }
    public var extensionProfile: String { model.extensionProfile }
    public var extensions: [SettingsExtension] { model.extensions }
    public var extensionsLoading: Bool { model.extensionsLoading }
    public var installingExtension: (profile: String, id: String)? { model.installingExtension }
    public func readExtensions(shownSpaceID: String?) { model.readExtensions(shownSpaceID: shownSpaceID) }
    public func refreshExtensions() { model.refreshExtensions() }
    public func selectExtensionProfile(_ profile: String) { model.selectExtensionProfile(profile) }
    @discardableResult
    public func setExtensionEnabled(_ id: String, _ enabled: Bool) -> Bool { model.setExtensionEnabled(id, enabled: enabled) }
    @discardableResult
    public func setExtensionSiteAccess(_ id: String, _ access: ExtensionSiteAccess) -> Bool {
        model.setExtensionSiteAccess(id, access: access)
    }
    @discardableResult
    public func toggleExtensionPin(_ id: String) -> Bool { model.toggleExtensionPin(id) }
    public var extensionUpdateResult: (title: String, succeeded: Bool)? {
        guard let status = model.extensionUpdateStatus, status != .checking else { return nil }
        return (status.title, status != .failed)
    }
    public func pressCheckForExtensionUpdates() -> Bool {
        guard isVisible, pageID == "extensions", window.sheets.isEmpty, model.canCheckExtensionUpdates,
              let rect = marker("extensions-check-for-updates"),
              let point = windowPoint(topDown: rect) else { return false }
        return Self.clickWindowPoint(point, delivery: .queued, in: window)
    }
    public func otherProfilesWithExtension(_ id: String) -> [String] {
        model.otherProfileExtensions.first { $0.id == id }?.profiles ?? []
    }
    public func extensionInstallError(_ id: String) -> String? { model.extensionInstallError(id) }
    public func pressInstallExtensionFromOtherProfile(_ id: String) -> Bool {
        let markerID = "extensions-install-\(id)"
        guard isVisible, pageID == "extensions", window.sheets.isEmpty, !extensionsLoading,
              installingExtension == nil, !otherProfilesWithExtension(id).isEmpty,
              let scroll = detailScrollView, let content, let rect = marker(markerID) else { return false }
        let visible = topDown(scroll.convert(scroll.bounds, to: content), in: content)
        if !visible.contains(rect) {
            scrollDetail(to: scroll.contentView.bounds.minY + rect.midY - visible.midY)
            window.contentView?.layoutSubtreeIfNeeded()
        }
        guard let rect = marker(markerID), let point = windowPoint(topDown: rect) else { return false }
        return Self.clickWindowPoint(point, delivery: .queued, in: window)
    }
    public func reviewExtension(_ id: String) { model.reviewExtension(id) }
    public func requestRemoveExtension(_ id: String) { model.requestRemoveExtension(id) }
    public var pendingRemoval: SettingsExtension? { model.pendingRemoval }
    public static func removeSheetTitle(for name: String) -> String {
        SettingsModel.removeSheetTitle(for: name)
    }
    public static let removeSheetText = SettingsModel.removeSheetText
    public func extensionMenuTitles(_ row: SettingsExtension) -> [String] {
        SettingsModel.extensionMenu(row).filter { $0 != .separator }.map(\.title)
    }
    public func extensionRow(id: String) -> SettingsExtension? { model.extensionRow(id: id) }

    // MARK: P5b, the General pane

    /// The pane's values and the same setters its menu, switch and Make Default call. The folder
    /// chooser is driven by `setDownloadDirectory` (the panel's own answer path), so no check
    /// shows a panel.
    public var defaultBrowserIsDefault: Bool { model.defaultBrowserIsDefault }
    public var generalLoaded: Bool { model.generalLoaded }
    public var searchSuggestionsEnabled: Bool { model.searchSuggestionsEnabled }
    public func setSearchSuggestionsEnabled(_ value: Bool) { model.setSearchSuggestionsEnabled(value) }

    public var startup: StartupBehavior { model.startup }
    public var startupLabel: String { model.startupLabel }
    public var downloads: DownloadDevice { model.downloads }
    public var downloadFolderName: String { model.downloadFolderName }
    public func readGeneral() { model.readGeneral() }
    public func makeDefaultBrowser() { model.makeDefaultBrowser() }
    public func refreshDefaultBrowser() { model.refreshDefaultBrowser() }
    public func setStartup(_ value: StartupBehavior) { model.setStartup(value) }
    public func setDownloadDirectory(_ url: URL) { model.setDownloadDirectory(url) }
    public func setAskWhereToSave(_ value: Bool) { model.setAskWhereToSave(value) }
    /// F1's reset: the record back to Chromium's own defaults, the path Clear…-equivalent the check
    /// needs to prove an empty folder clears the pref.
    public func resetDownloadDevice() { model.setDownloads(.board) }
    /// M4: puts a value the core does not hold in the model before a reopen, so the check's
    /// `startup_reopen` can only pass on a read that really answered.
    public func resetGeneralForRead() {
        model.startup = .restoreWindows
        model.downloads = .board
    }
    public func openGeneralPane() { model.navigate(.general) }

    // MARK: U27p, the Privacy pane
    /// The record the pane draws, read from the core, and the same setters its menu and switch call.
    public var privacy: PrivacySettings { model.privacy }
    public var privacyProfile: String { model.privacyProfile }
    public var privacyLoaded: Bool { model.privacyLoaded }
    public func readPrivacy(shownSpaceID: String?) { model.readPrivacy(shownSpaceID: shownSpaceID) }
    /// M4: puts a value the core does not hold in the model before a reopen, so the check's
    /// `reopen_reads_record` can only pass on a read that really answered.
    public func resetPrivacyForRead() { model.privacy = .board }
    public func setThirdPartyCookies(_ value: ThirdPartyCookies) { model.setThirdPartyCookies(value) }
    public func setGlobalPrivacyControl(_ value: Bool) { model.setGlobalPrivacyControl(value) }
    public func setHistoryRetention(_ value: HistoryRetention) { model.setHistoryRetention(value) }
    /// P4's sheet: the same open, choose, cancel and Clear the pane and the sheet call.
    public var clearSheetShown: Bool { model.clearSheetShown }
    public var clearSheetVisible: Bool { window.attachedSheet != nil }
    public var clearRange: ClearBrowsingRange { model.clearRange }
    public var clearTypes: ClearBrowsingTypes { model.clearTypes }
    public var clearing: Bool { model.clearing }
    package var clearError: String? { model.error }
    package func openPrivacyPane() { model.navigate(.privacy) }
    public func openClearSheet() { model.openClearSheet() }
    public func cancelClearSheet() { model.cancelClearSheet() }
    public func confirmClearSheet() { model.confirmClearSheet() }
    public func setClearRange(_ value: ClearBrowsingRange) { model.clearRange = value }
    public func setClearTypes(_ value: ClearBrowsingTypes) { model.clearTypes = value }
    /// A marker inside the sheet the window presents, top-down in the sheet's own content.
    public func sheetMarker(_ id: String) -> NSRect? {
        guard let content = window.attachedSheet?.contentView else { return nil }
        guard let view = views(content).first(where: { $0.identifier?.rawValue == id }) else { return nil }
        return topDown(view.convert(view.bounds, to: content), in: content)
    }
    public var clearSheetTitle: String? {
        guard let content = window.attachedSheet?.contentView else { return nil }
        return views(content).compactMap { $0 as? NSTextField }.first { $0.stringValue == "Clear browsing data" }?.stringValue
    }

    // MARK: frames

    private var content: NSView? { window.contentView }

    private func views(_ root: NSView) -> [NSView] { [root] + root.subviews.flatMap(views) }

    /// Frames are reported top-down whatever the content view's own flip is: a smaller y is
    /// higher on screen, so a check can say "above", "below" and "gap" without knowing AppKit's
    /// convention. The greys read in the same space.
    private func topDown(_ rect: NSRect, in content: NSView) -> NSRect {
        guard !content.isFlipped else { return rect }
        return NSRect(x: rect.minX, y: content.bounds.height - rect.maxY, width: rect.width, height: rect.height)
    }

    /// The frame of a marker's view, top-down in the window content's coordinates.
    public func marker(_ id: String) -> NSRect? {
        guard let content else { return nil }
        guard let view = views(content).first(where: { $0.identifier?.rawValue == id }) else { return nil }
        return topDown(view.convert(view.bounds, to: content), in: content)
    }

    /// Every marker whose identifier starts with `prefix`, top to bottom.
    public func markers(prefix: String) -> [(id: String, frame: NSRect)] {
        guard let content else { return [] }
        return views(content).compactMap { view in
            guard let id = view.identifier?.rawValue, id.hasPrefix(prefix) else { return nil }
            return (id, topDown(view.convert(view.bounds, to: content), in: content))
        }.sorted { $0.frame.minY < $1.frame.minY }
    }

    /// The rail's rows in rail order (their markers carry the pane ids).
    public var railRows: [(id: String, frame: NSRect)] { markers(prefix: "rail-") }
    public var railWidth: CGFloat? { marker(SettingsModel.railMarkerID)?.width }

    // MARK: pixels

    /// Samples a shadowless window capture at points in the markers' top-down content coordinates.
    public func greys(at points: [NSPoint], in bitmap: NSBitmapImageRep) -> [Int?] {
        guard let content, !window.frame.isEmpty else { return points.map { _ in nil } }
        let frame = window.frame
        let contentFrame = window.convertToScreen(content.convert(content.bounds, to: nil))
        let scaleX = CGFloat(bitmap.pixelsWide) / frame.width
        let scaleY = CGFloat(bitmap.pixelsHigh) / frame.height
        return points.map { point in
            let x = (contentFrame.minX - frame.minX + point.x) * scaleX
            let y = (frame.maxY - contentFrame.maxY + point.y) * scaleY
            guard x >= 0, y >= 0, x < CGFloat(bitmap.pixelsWide), y < CGFloat(bitmap.pixelsHigh) else { return nil }
            return bitmap.colorAt(x: Int(x), y: Int(y))?.usingColorSpace(.deviceGray).map { Int(($0.whiteComponent * 255).rounded()) }
        }
    }

    // MARK: the detail pane

    /// The pane's scroll view: the detail split item's, not the rail's.
    public var detailScrollView: NSScrollView? {
        guard let split = window.contentViewController as? NSSplitViewController,
              split.splitViewItems.count > 1 else { return nil }
        let detail = split.splitViewItems[1].viewController.view
        return views(detail).compactMap { $0 as? NSScrollView }.first
    }

    public var detailScrollOffset: CGFloat? { detailScrollView?.contentView.bounds.minY }

    /// Scrolls the pane like a pointer would, so the header fade and the scroll-to-row paths run.
    @discardableResult
    public func scrollDetail(to y: CGFloat) -> Bool {
        guard let scroll = detailScrollView else { return false }
        scroll.contentView.scroll(to: NSPoint(x: 0, y: max(0, y)))
        scroll.reflectScrolledClipView(scroll.contentView)
        return true
    }

    public var headerProgress: Double { model.headerProgress }
    public var pageID: String { model.page.searchKey }
}
