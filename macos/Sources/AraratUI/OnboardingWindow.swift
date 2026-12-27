import AppKit
import AraratKit
import SwiftUI

/// The onboarding window's measurements: the boards' 640 × 480 sheet, its 48 pt content margins,
/// 32 pt flat buttons at an 8 pt radius, 40 pt list rows in a 12 pt card, and the five step dots.
/// Board values are kept as drawn (44 pt top, 28 pt title, 12 pt card radius, 20 pt footer gaps),
/// as the other settings and bar metrics do; only the board's 6 pt dot and 30 pt button were
/// rounded to 8 and 32, the two sizes the app sets rather than measures.
public enum OnboardingMetrics {
    public static let size = NSSize(width: 640, height: 480)
    public static let margin: CGFloat = 48
    public static let top: CGFloat = 44
    public static let footerHeight: CGFloat = 32
    public static let bottom: CGFloat = 24
    public static let gap: CGFloat = 8
    public static let titleSize: CGFloat = 22
    public static let bodySize: CGFloat = 13
    public static let titleHeight: CGFloat = 28
    public static let rowHeight: CGFloat = 40
    public static let cardRadius: CGFloat = 12
    public static let buttonHeight: CGFloat = 32
    public static let buttonRadius: CGFloat = 8
    public static let buttonPadding: CGFloat = 16
    public static let dot: CGFloat = 8
    public static let columnGap: CGFloat = 16
}

public enum OnboardingColor {
    public static let background = NSColor.white
    public static let foreground = NSColor(srgbRed: 0x1D / 255, green: 0x1D / 255, blue: 0x1F / 255, alpha: 1)
    public static let secondary = NSColor(srgbRed: 0x6E / 255, green: 0x6E / 255, blue: 0x73 / 255, alpha: 1)
    public static let card = NSColor(srgbRed: 0xF7 / 255, green: 0xF7 / 255, blue: 0xF7 / 255, alpha: 1)
    public static let hairline = NSColor(white: 0, alpha: 0.08)
    public static let secondaryButton = NSColor(white: 0, alpha: 0.07)
    public static let secondaryButtonPressed = NSColor(white: 0, alpha: 0.11)
    public static let primaryButton = NSColor(srgbRed: 0x1D / 255, green: 0x1D / 255, blue: 0x1F / 255, alpha: 1)
    public static let primaryButtonPressed = NSColor(srgbRed: 0x34 / 255, green: 0x34 / 255, blue: 0x3A / 255, alpha: 1)
    public static let danger = NSColor(srgbRed: 0xC4 / 255, green: 0x00 / 255, blue: 0x1A / 255, alpha: 1)
    public static let dotOff = NSColor(srgbRed: 0xC8 / 255, green: 0xC8 / 255, blue: 0xCE / 255, alpha: 1)
}

/// U27j's window: a 640 × 480 sheet whose content is redrawn for each stage. AppKit views rather
/// than SwiftUI so every element carries a marker identifier the VM check reads (the VM's
/// accessibility tree is empty in process, as `SidebarChecks.swift` says).
@MainActor
public final class OnboardingWindowController: NSWindowController, NSWindowDelegate {
    public var onDismiss: (() -> Void)?

    public func windowShouldClose(_ sender: NSWindow) -> Bool {
        guard model.stage == .progress else { return true }
        sender.orderOut(nil)
        return false
    }

    public func windowWillClose(_ notification: Notification) {
        onDismiss?()
    }

    public let model: OnboardingModel
    private var hasOpened = false

    public init(model: OnboardingModel) {
        self.model = model
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: OnboardingMetrics.size),
                              styleMask: [.titled, .closable], backing: .buffered, defer: false)
        window.title = "Ararat"
        window.isReleasedWhenClosed = false
        window.backgroundColor = OnboardingColor.background
        window.contentMinSize = OnboardingMetrics.size
        window.contentMaxSize = OnboardingMetrics.size
        let content = OnboardingContentView(model: model)
        content.autoresizingMask = [.width, .height]
        window.contentView = content
        super.init(window: window)
        model.onChange = { [weak content] in content?.render() }
        window.delegate = self
        model.onFinish = { [weak self] in self?.window?.performClose(nil) }
        content.render()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    public func open() {
        guard let window else { return }
        if !hasOpened {
            window.center()
            hasOpened = true
        }
        showWindow(nil)
        window.makeKeyAndOrderFront(nil)
    }

    public func checkProbe() -> OnboardingCheckProbe? {
        guard let window, let content = window.contentView as? OnboardingContentView else { return nil }
        return OnboardingCheckProbe(controller: self, window: window, content: content)
    }

    @discardableResult
    public func checkClick(_ id: String) -> Bool {
        guard let content = window?.contentView as? OnboardingContentView, let button = content.button(id), button.isEnabled else { return false }
        button.performClick(nil)
        content.render()
        return true
    }

    public func checkRender() {
        (window?.contentView as? OnboardingContentView)?.render()
    }
}

/// What the VM check reads: the stage and its copy, the rows, the frames the markers name, and
/// the buttons (clicked through the same action a pointer runs).
@MainActor
public final class OnboardingCheckProbe {
    private let controller: OnboardingWindowController
    private let window: NSWindow
    private let content: OnboardingContentView

    init(controller: OnboardingWindowController, window: NSWindow, content: OnboardingContentView) {
        self.controller = controller
        self.window = window
        self.content = content
    }

    public var model: OnboardingModel { controller.model }
    public var windowFrame: NSRect { window.frame }
    public var contentSize: NSSize { content.bounds.size }
    public var isVisible: Bool { window.isVisible }
    public var stage: OnboardingModel.Stage { model.stage }
    public var stageName: String { OnboardingCheckProbe.name(stage) }
    public var title: String { content.text("onboarding-title") }
    public var subtitle: String { content.text("onboarding-subtitle") }
    public var summaryLine: String { content.text("onboarding-summary") }
    public var errorMessage: String { content.text("onboarding-error") }
    public var reportLines: [String] { content.texts(prefix: "onboarding-line-") }
    public var spaceRows: [(id: String, text: String)] {
        content.markers(prefix: "onboarding-space-").map { ($0.id, content.text($0.id)) }
    }
    public var importChoices: [String] {
        content.markers(prefix: "onboarding-choice-").compactMap { content.button($0.id)?.title }
    }
    public var currentImportStep: String { content.text("onboarding-current-step") }
    public func buttonTitle(_ id: String) -> String? { content.button(id)?.title }
    public var dots: Int { content.markers(prefix: "onboarding-dot-").count }
    public var filledDots: Int {
        content.markers(prefix: "onboarding-dot-").count { content.dotIsFilled($0.id) }
    }
    public var buttons: [String] { content.markers(prefix: "onboarding-").filter { content.button($0.id) != nil }.map(\.id) }

    public func frame(_ id: String) -> NSRect? { content.markerFrame(id) }
    /// The title field inside a row marker, in the content's coordinates: the completion report's
    /// check reads it to see the wrapped line stay inside the card.
    public func titleFrame(of rowID: String) -> NSRect? { content.titleFrame(rowID: rowID) }
    public func layout() { content.layoutSubtreeIfNeeded() }
    public func render() { controller.checkRender() }

    @discardableResult
    public func click(_ id: String) -> Bool {
        let clicked = controller.checkClick(id)
        content.layoutSubtreeIfNeeded()
        return clicked
    }

    public static func name(_ stage: OnboardingModel.Stage) -> String {
        switch stage {
        case .whatToImport: return "what-to-import"
        case .checkingImport: return "checking-import"
        case .importUnavailable: return "import-unavailable"
        case .defaultBrowser: return "default-browser"
        case .receiving: return "receiving"
        case .confirmImport: return "confirm-import"
        case .progress: return "progress"
        case .done: return "done"
        case .error: return "error"
        }
    }
}

// MARK: - The drawing

/// The window's one content view: `render()` clears and rebuilds the stage's views, so every
/// frame and marker the check reads is the state the model is in.
@MainActor
final class OnboardingContentView: NSView {
    let model: OnboardingModel
    private var dotFilled = Set<String>()

    init(model: OnboardingModel) {
        self.model = model
        super.init(frame: NSRect(origin: .zero, size: OnboardingMetrics.size))
        wantsLayer = true
        layer?.backgroundColor = OnboardingColor.background.cgColor
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override var isFlipped: Bool { true }

    // MARK: rendering

    func render() {
        subviews.forEach { $0.removeFromSuperview() }
        dotFilled.removeAll()
        let width = bounds.width > 0 ? bounds.width : OnboardingMetrics.size.width
        let height = bounds.height > 0 ? bounds.height : OnboardingMetrics.size.height
        let contentWidth = width - OnboardingMetrics.margin * 2
        let footerY = height - OnboardingMetrics.bottom - OnboardingMetrics.footerHeight
        let importTitle = "Choose what comes along"
        var y = OnboardingMetrics.top

        switch model.stage {
        case .whatToImport:
            title(importTitle, width: width, y: &y)
            body("Workspace includes your spaces, tabs, favorites, looks and Air Traffic Control routes.",
                 width: width, y: &y)
            y += 16
            let column = (contentWidth - OnboardingMetrics.columnGap) / 2
            var choices: [NSView] = OnboardingImportChoice.allCases.map { choice in
                let button = NSButton(checkboxWithTitle: choice.rawValue, target: self,
                                      action: #selector(toggleImportChoice(_:)))
                button.identifier = NSUserInterfaceItemIdentifier("onboarding-choice-\(choice.rawValue)")
                button.state = model.importChoices.contains(choice) ? .on : .off
                button.appearance = NSAppearance(named: .aqua)
                button.isEnabled = model.canChooseImport
                return button
            }
            if model.hasEarlierArcImport {
                let hint = label("Checking this imports your spaces again.", size: 11,
                                 weight: .regular, color: OnboardingColor.secondary)
                choices.insert(hint, at: 1)
            }
            if model.syncActive {
                let workspace = choices.removeFirst()
                workspace.frame = NSRect(x: OnboardingMetrics.margin, y: y, width: 100, height: 24)
                addSubview(workspace)
                let notice = label("Sync is on. Import your workspace on one Mac only. It appears on your other Macs.",
                                   size: 11, weight: .regular, color: OnboardingColor.foreground)
                notice.frame = NSRect(x: workspace.frame.maxX + 4, y: y + 5, width: contentWidth - 104, height: 16)
                addSubview(notice)
                y += 32
                if model.hasEarlierArcImport {
                    let hint = choices.removeFirst()
                    hint.frame = NSRect(x: OnboardingMetrics.margin + 20, y: y - 6, width: contentWidth - 20, height: 18)
                    addSubview(hint)
                    y += 16
                }
            }
            let leftHeading = label("Spaces, with their profiles", size: 11, weight: .semibold, color: OnboardingColor.secondary)
            leftHeading.frame = NSRect(x: OnboardingMetrics.margin, y: y, width: column, height: 16)
            addSubview(leftHeading)
            y += 20
            let spaceCard = card(rows: spaceRows(), x: OnboardingMetrics.margin, y: y, width: column)
            addSubview(fitCard(spaceCard, height: footerY - y - 12))
            let choicesX = OnboardingMetrics.margin + column + OnboardingMetrics.columnGap
            let choicesCard = card(rows: choices, x: choicesX, y: y, width: column)
            addSubview(choicesCard)
            let keychain = label("macOS may ask for access to Arc Safe Storage when you import passwords.",
                                 size: 11, weight: .regular, color: OnboardingColor.secondary)
            keychain.lineBreakMode = .byWordWrapping
            keychain.maximumNumberOfLines = 2
            keychain.frame = NSRect(x: choicesX + 12, y: choicesCard.frame.maxY + 8,
                                    width: column - 24, height: 32)
            addSubview(keychain)
        case .checkingImport:
            title(importTitle, width: width, y: &y)
            currentImportStep(y: y, width: contentWidth)
        case .importUnavailable(let message):
            let arcNotFound = message == OnboardingModel.arcNotFoundMessage
            title(arcNotFound ? message : "Ararat couldn’t read your Arc data", width: width, y: &y)
            body("You can start using Ararat without importing.", width: width, y: &y)
            if !arcNotFound {
                y += 16
                addSubview(detail(message, id: "onboarding-error", color: OnboardingColor.danger, y: y, width: contentWidth))
            }
        case .defaultBrowser:
            appIcon(y: &y, width: width)
            title("Make Ararat your default browser?", width: width, y: &y, centered: true)
            body("Links from other apps open in the space that Air Traffic Control picks.", width: width, y: &y, centered: true)
        case .confirmImport(let heading):
            title(heading, width: width, y: &y)
            body("If you imported from Arc on another Mac, importing now could undo your changes to tab names and locations there.",
                 width: width, y: &y)
        case .receiving, .progress:
            title("Importing from Arc", width: width, y: &y)
            currentImportStep(y: y, width: contentWidth)
        case .done:
            let heading = model.workspaceRefused ? "Arc import finished" : "Arc import complete"
            title(model.summary == nil ? heading : "Your spaces are here", width: width, y: &y)
            if let summary = model.summary {
                body(summary.line, width: width, y: &y, id: "onboarding-summary")
            }
            y += 16
            if !model.lines.isEmpty {
                let heading = label("Import report", size: 11, weight: .semibold, color: OnboardingColor.secondary)
                heading.frame = NSRect(x: OnboardingMetrics.margin + 12, y: y, width: contentWidth - 12, height: 16)
                addSubview(heading)
                y += 20
                let report = card(rows: model.lines.map { lineRow($0) }, x: OnboardingMetrics.margin, y: y, width: contentWidth)
                addSubview(fitCard(report, height: footerY - y - 12))
            }
        case .error(let message, let mayHaveImported):
            title("The import stopped", width: width, y: &y, centered: true)
            body(mayHaveImported ? "Nothing in Arc was changed." : "Nothing was imported. Nothing in Arc was changed.",
                 width: width, y: &y, centered: true)
            y += 16
            addSubview(detail(message, id: "onboarding-error", color: OnboardingColor.danger, y: y, width: contentWidth))
        }

        addSubview(footer(width: width, y: footerY))
        updateImportButton()
    }

    @objc private func toggleImportChoice(_ sender: NSButton) {
        guard let choice = OnboardingImportChoice(rawValue: sender.title) else { return }
        model.setImportChoice(choice, enabled: sender.state == .on)
        updateImportButton()
    }

    private func updateImportButton() {
        guard model.stage == .whatToImport, let button = button("onboarding-next") else { return }
        button.isEnabled = model.canImport
        button.alphaValue = button.isEnabled ? 1 : 0.45
    }

    // MARK: pieces

    private func title(_ text: String, width: CGFloat, y: inout CGFloat, centered: Bool = false) {
        let field = label(text, size: OnboardingMetrics.titleSize, weight: .bold, color: OnboardingColor.foreground)
        field.identifier = NSUserInterfaceItemIdentifier("onboarding-title")
        field.frame = NSRect(x: OnboardingMetrics.margin, y: y, width: width - OnboardingMetrics.margin * 2, height: OnboardingMetrics.titleHeight)
        field.alignment = centered ? .center : .left
        addSubview(field)
        y += OnboardingMetrics.titleHeight
    }

    private func appIcon(y: inout CGFloat, width: CGFloat) {
        let view = NSImageView()
        view.image = NSApp.applicationIconImage
        view.imageScaling = .scaleProportionallyUpOrDown
        view.frame = NSRect(x: (width - 64) / 2, y: y, width: 64, height: 64)
        addSubview(view)
        y += 64 + 8
    }

    private func body(_ text: String, width: CGFloat, y: inout CGFloat, centered: Bool = false, id: String = "onboarding-subtitle") {
        let field = label(text, size: OnboardingMetrics.bodySize, weight: .regular, color: OnboardingColor.secondary)
        field.identifier = NSUserInterfaceItemIdentifier(id)
        field.lineBreakMode = .byWordWrapping
        field.maximumNumberOfLines = 2
        let height: CGFloat = 36
        field.frame = NSRect(x: OnboardingMetrics.margin, y: y + 4, width: width - OnboardingMetrics.margin * 2, height: height)
        field.alignment = centered ? .center : .left
        addSubview(field)
        y += 4 + height
    }

    private func button(_ id: String, _ title: String, primary: Bool, action: Selector, x: CGFloat, y: CGFloat) -> OnboardingButton {
        let button = OnboardingButton(title: title, primary: primary, identifier: id, target: model, action: action)
        button.frame = NSRect(x: x, y: y, width: button.fittingWidth, height: OnboardingMetrics.buttonHeight)
        return button
    }

    private func footer(width: CGFloat, y: CGFloat) -> NSView {
        let footer = NSView(frame: NSRect(x: OnboardingMetrics.margin, y: y, width: width - OnboardingMetrics.margin * 2, height: OnboardingMetrics.footerHeight))
        let dotY = (OnboardingMetrics.footerHeight - OnboardingMetrics.dot) / 2
        for index in 0..<5 {
            let dot = NSView(frame: NSRect(x: CGFloat(index) * (OnboardingMetrics.dot + OnboardingMetrics.gap), y: dotY,
                                           width: OnboardingMetrics.dot, height: OnboardingMetrics.dot))
            dot.identifier = NSUserInterfaceItemIdentifier("onboarding-dot-\(index)")
            dot.wantsLayer = true
            dot.layer?.cornerRadius = OnboardingMetrics.dot / 2
            let filled = model.dotIndex.map { index <= $0 } ?? false
            dot.layer?.backgroundColor = (filled ? OnboardingColor.foreground : OnboardingColor.dotOff).cgColor
            if filled { dotFilled.insert("onboarding-dot-\(index)") }
            footer.addSubview(dot)
        }
        var trailing = footer.bounds.width
        func place(_ button: OnboardingButton) {
            trailing -= button.frame.width
            button.frame.origin = NSPoint(x: trailing, y: (OnboardingMetrics.footerHeight - OnboardingMetrics.buttonHeight) / 2)
            footer.addSubview(button)
            trailing -= OnboardingMetrics.gap
        }
        // The specs are the board's left-to-right order; place runs from the right edge, so it
        // walks them backwards to leave the first spec leftmost.
        for spec in footerButtons().reversed() {
            place(button(spec.id, spec.title, primary: spec.primary, action: spec.action, x: 0, y: 0))
        }
        return footer
    }

    private struct ButtonSpec {
        let id: String
        let title: String
        let primary: Bool
        let action: Selector
    }

    private func footerButtons() -> [ButtonSpec] {
        switch model.stage {
        case .whatToImport:
            return [ButtonSpec(id: "onboarding-next", title: "Import", primary: true, action: #selector(OnboardingModel.next(_:)))]
        case .defaultBrowser:
            return [ButtonSpec(id: "onboarding-not-now", title: "Not Now", primary: false, action: #selector(OnboardingModel.notNowFromWindow(_:))),
                    ButtonSpec(id: "onboarding-set-default", title: "Set as Default", primary: true, action: #selector(OnboardingModel.setDefaultFromWindow(_:)))]
        case .confirmImport:
            return [ButtonSpec(id: "onboarding-import-anyway", title: "Import Anyway", primary: false, action: #selector(OnboardingModel.importAnywayFromWindow(_:))),
                    ButtonSpec(id: "onboarding-later", title: "Later", primary: true, action: #selector(OnboardingModel.startFreshFromWindow(_:)))]
        case .checkingImport, .receiving, .progress:
            return []
        case .importUnavailable:
            return [ButtonSpec(id: "onboarding-copy-details", title: "Copy Details", primary: false, action: #selector(OnboardingModel.copyDetailsFromWindow(_:))),
                    ButtonSpec(id: "onboarding-start-fresh", title: model.finishWithoutImportTitle, primary: false, action: #selector(OnboardingModel.startFreshFromWindow(_:))),
                    ButtonSpec(id: "onboarding-next", title: "Try Again", primary: true, action: #selector(OnboardingModel.next(_:)))]
        case .done:
            return [ButtonSpec(id: "onboarding-continue", title: "Continue", primary: true, action: #selector(OnboardingModel.finishFromWindow(_:)))]
        case .error:
            return [ButtonSpec(id: "onboarding-copy-details", title: "Copy Details", primary: false, action: #selector(OnboardingModel.copyDetailsFromWindow(_:))),
                    ButtonSpec(id: "onboarding-start-fresh", title: model.finishWithoutImportTitle, primary: false, action: #selector(OnboardingModel.startFreshFromWindow(_:))),
                    ButtonSpec(id: "onboarding-retry", title: "Try Again", primary: true, action: #selector(OnboardingModel.retryFromWindow(_:)))]
        }
    }

    private func spaceRows() -> [OnboardingRowView] {
        if model.usesArcDirectory && model.spaceRows.isEmpty {
            return [OnboardingRowView(id: "onboarding-spaces", title: "Arc spaces",
                                      subtitle: "Pinned tabs and folders")]
        }
        return model.spaceRows.map { space in
            OnboardingRowView(id: "onboarding-space-\(space.id)", title: space.title,
                              subtitle: "Profile \(space.profileName) · \(space.pinnedCount) pinned")
        }
    }

    private func fitCard(_ card: NSView, height: CGFloat) -> NSView {
        guard card.frame.height > height else { return card }
        let scroll = NSScrollView(frame: NSRect(origin: card.frame.origin,
                                                size: NSSize(width: card.frame.width, height: height)))
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.scrollerStyle = .overlay
        card.setFrameOrigin(.zero)
        scroll.documentView = card
        return scroll
    }

    private func currentImportStep(y: CGFloat, width: CGFloat) {
        guard let step = model.currentImportStep else { return }
        let indicator = NSProgressIndicator(frame: NSRect(x: OnboardingMetrics.margin, y: y, width: 16, height: 16))
        indicator.style = .spinning
        indicator.isIndeterminate = true
        indicator.setAccessibilityLabel(step)
        addSubview(indicator)
        indicator.startAnimation(nil)
        let field = label(step, size: 13, weight: .medium, color: OnboardingColor.foreground)
        field.identifier = NSUserInterfaceItemIdentifier("onboarding-current-step")
        field.frame = NSRect(x: OnboardingMetrics.margin + 24, y: y, width: width - 24, height: 18)
        addSubview(field)
    }

    private func lineRow(_ line: OnboardingReportLine) -> OnboardingRowView {
        let row = OnboardingRowView(id: "onboarding-line-\(line.id)", title: line.text, subtitle: "", wraps: true)
        return row
    }

    /// The card stacks its rows at the height each one asks for: a report line is 31 pt for one
    /// line and 48 pt for two, as F-Import's "Imported differently" card draws them, and the fixed
    /// rows keep the board's 40 pt.
    private func card(rows: [NSView], x: CGFloat, y: CGFloat, width: CGFloat) -> NSView {
        let heights = rows.map { row in
            if row is NSTextField { return CGFloat(18) }
            return (row as? OnboardingRowView)?.height(forWidth: width) ?? OnboardingMetrics.rowHeight
        }
        let height = heights.reduce(0, +) + 2
        let card = OnboardingFlippedView(frame: NSRect(x: x, y: y, width: width, height: height))
        card.wantsLayer = true
        card.layer?.backgroundColor = OnboardingColor.card.cgColor
        card.layer?.cornerRadius = OnboardingMetrics.cardRadius
        card.layer?.masksToBounds = true
        var top: CGFloat = 1
        for (index, row) in rows.enumerated() {
            row.frame = NSRect(x: 0, y: top, width: width, height: heights[index])
            if let checkbox = row as? NSButton {
                let inset: CGFloat = 12
                checkbox.frame = checkbox.frame.insetBy(dx: inset, dy: 6)
            } else if row is NSTextField {
                row.frame.origin.x = 32
                row.frame.size.width -= 44
            }
            card.addSubview(row)
            if index > 0 {
                let hairline = NSView(frame: NSRect(x: 12, y: top, width: width - 24, height: 1))
                hairline.wantsLayer = true
                hairline.layer?.backgroundColor = OnboardingColor.hairline.cgColor
                card.addSubview(hairline)
            }
            top += heights[index]
        }
        return card
    }

    private func detail(_ message: String, id: String, color: NSColor, y: CGFloat, width: CGFloat) -> NSView {
        let box = OnboardingFlippedView(frame: NSRect(x: OnboardingMetrics.margin, y: y, width: width, height: 56))
        box.wantsLayer = true
        box.layer?.backgroundColor = OnboardingColor.card.cgColor
        box.layer?.cornerRadius = 8
        let field = label(message, size: 11, weight: .regular, color: color)
        field.identifier = NSUserInterfaceItemIdentifier(id)
        field.lineBreakMode = .byWordWrapping
        field.maximumNumberOfLines = 3
        field.frame = NSRect(x: 12, y: 8, width: width - 24, height: 40)
        box.addSubview(field)
        return box
    }

    private func label(_ text: String, size: CGFloat, weight: NSFont.Weight, color: NSColor) -> NSTextField {
        let field = NSTextField(wrappingLabelWithString: text)
        field.font = .systemFont(ofSize: size, weight: weight)
        field.textColor = color
        field.isEditable = false
        field.isSelectable = false
        field.drawsBackground = false
        field.isBordered = false
        return field
    }

    // MARK: the check's reads

    func button(_ id: String) -> NSButton? {
        descendants(of: self).first { $0.identifier?.rawValue == id } as? NSButton
    }

    func text(_ id: String) -> String {
        guard let view = descendants(of: self).first(where: { $0.identifier?.rawValue == id }) else { return "" }
        if let field = view as? NSTextField { return field.stringValue }
        return descendants(of: view).compactMap { ($0 as? NSTextField)?.stringValue }.joined(separator: " ")
    }

    func texts(prefix: String) -> [String] {
        markers(prefix: prefix).map { text($0.id) }
    }

    func markers(prefix: String) -> [(id: String, frame: NSRect)] {
        descendants(of: self).compactMap { view in
            guard let id = view.identifier?.rawValue, id.hasPrefix(prefix) else { return nil }
            return (id, markerFrame(id) ?? .zero)
        }.sorted { $0.frame.minY < $1.frame.minY }
    }

    func markerFrame(_ id: String) -> NSRect? {
        guard let view = descendants(of: self).first(where: { $0.identifier?.rawValue == id }) else { return nil }
        return view.convert(view.bounds, to: self)
    }

    func titleFrame(rowID: String) -> NSRect? {
        guard let row = descendants(of: self).first(where: { $0.identifier?.rawValue == rowID }),
              let field = row.subviews.compactMap({ $0 as? NSTextField }).first else { return nil }
        return field.convert(field.bounds, to: self)
    }

    func dotIsFilled(_ id: String) -> Bool { dotFilled.contains(id) }

    private func descendants(of view: NSView) -> [NSView] {
        [view] + view.subviews.flatMap(descendants)
    }
}

/// A 40 pt list row: title, optional 11 pt subtitle, the board's 16 pt inset. Flipped, so the
/// title sits above the subtitle and a card's rows run top-down in the order it is given. A row
/// that wraps (the completion report's lines) takes the row's whole width and the height its text
/// needs — 31 pt for one line, 48 for two — so a long line breaks inside the card instead of
/// running past its edge.
@MainActor
final class OnboardingRowView: NSView {
    override var isFlipped: Bool { true }
    private let titleField: NSTextField
    private let subtitleField: NSTextField?
    private let wraps: Bool
    private static let titleFont = NSFont.systemFont(ofSize: 13, weight: .semibold)
    /// The card's two heights for a report line, from F-Import's "Imported differently" card
    /// (padding 7, line height 17).
    static let oneLineHeight: CGFloat = 31
    static let twoLineHeight: CGFloat = 48

    init(id: String, title: String, subtitle: String, wraps: Bool = false) {
        self.wraps = wraps
        titleField = NSTextField(wrappingLabelWithString: title)
        subtitleField = subtitle.isEmpty ? nil : NSTextField(wrappingLabelWithString: subtitle)
        super.init(frame: .zero)
        identifier = NSUserInterfaceItemIdentifier(id)
        titleField.font = Self.titleFont
        titleField.textColor = OnboardingColor.foreground
        titleField.lineBreakMode = wraps ? .byWordWrapping : .byTruncatingTail
        titleField.maximumNumberOfLines = wraps ? 0 : 1
        addSubview(titleField)
        if let subtitleField {
            subtitleField.font = .systemFont(ofSize: 11)
            subtitleField.textColor = OnboardingColor.secondary
            subtitleField.maximumNumberOfLines = 1
            addSubview(subtitleField)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    func height(forWidth width: CGFloat) -> CGFloat {
        guard wraps else { return OnboardingMetrics.rowHeight }
        let bounds = NSRect(x: 0, y: 0, width: max(0, width - 32), height: .greatestFiniteMagnitude)
        let height = ceil(titleField.cell?.cellSize(forBounds: bounds).height ?? 0)
        return height <= 17 ? Self.oneLineHeight : max(Self.twoLineHeight, height + 14)
    }

    override func layout() {
        super.layout()
        // The fields take the row's width less the board's 16 pt inset, so their frames never
        // depend on the order the card sets the row's frame in.
        let width = max(0, bounds.width - 32)
        if wraps {
            titleField.frame = bounds.insetBy(dx: 16, dy: 7)
        } else if subtitleField == nil {
            titleField.frame = NSRect(x: 16, y: 12, width: width, height: 17)
        } else {
            titleField.frame = NSRect(x: 16, y: 4, width: width, height: 17)
            subtitleField?.frame = NSRect(x: 16, y: 21, width: width, height: 14)
        }
    }
}

/// A top-down container for the cards and the error/warning box.
@MainActor
final class OnboardingFlippedView: NSView {
    override var isFlipped: Bool { true }
}

/// The flat 32 pt button the boards draw.
@MainActor
final class OnboardingButton: NSButton {
    private let primary: Bool
    private let resting: NSColor

    init(title: String, primary: Bool, identifier: String, target: AnyObject?, action: Selector) {
        self.primary = primary
        self.resting = primary ? OnboardingColor.primaryButton : OnboardingColor.secondaryButton
        super.init(frame: .zero)
        self.title = title
        self.identifier = NSUserInterfaceItemIdentifier(identifier)
        self.target = target
        self.action = action
        isBordered = false
        wantsLayer = true
        font = .systemFont(ofSize: 13, weight: .medium)
        contentTintColor = primary ? .white : OnboardingColor.foreground
        layer?.backgroundColor = resting.cgColor
        layer?.cornerRadius = OnboardingMetrics.buttonRadius
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override var isHighlighted: Bool {
        didSet { layer?.backgroundColor = (isHighlighted ? (primary ? OnboardingColor.primaryButtonPressed : OnboardingColor.secondaryButtonPressed) : resting).cgColor }
    }

    var fittingWidth: CGFloat {
        let width = (title as NSString).size(withAttributes: [.font: font ?? .systemFont(ofSize: 13)]).width
        return max(88, ceil(width) + OnboardingMetrics.buttonPadding * 2)
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
    }
}

// MARK: - The model's window actions

/// The buttons are the model's targets, so a click runs the same method a test calls. The selectors
/// exist only to give NSButton its action; they forward to the model's public methods.
extension OnboardingModel {
    @objc public func next(_ sender: Any?) { advance() }
    @objc func importAnywayFromWindow(_ sender: Any?) { importAnyway() }
    @objc public func startFreshFromWindow(_ sender: Any?) { startFresh() }
    @objc public func setDefaultFromWindow(_ sender: Any?) { setAsDefault() }
    @objc public func notNowFromWindow(_ sender: Any?) { notNow() }
    @objc public func finishFromWindow(_ sender: Any?) { startFresh() }
    @objc public func retryFromWindow(_ sender: Any?) { retry() }
    @objc public func copyDetailsFromWindow(_ sender: Any?) { copyDetails() }
}
