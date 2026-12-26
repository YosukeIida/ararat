import AppKit
import AraratKit

@MainActor
final class EmptyPageHints: NSView {
    static let hintGap: CGFloat = 10
    static let labelSize: CGFloat = 13
    static let lightCardFill = NSColor.white

    static func cardFill(for appearance: NSAppearance) -> NSColor {
        appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? .windowBackgroundColor : lightCardFill
    }

    private let hints = NSStackView()

    override init(frame: NSRect) {
        super.init(frame: frame)
        hints.orientation = .vertical
        hints.alignment = .centerX
        hints.spacing = Self.hintGap
        hints.translatesAutoresizingMaskIntoConstraints = false
        addSubview(hints)
        NSLayoutConstraint.activate([
            hints.centerXAnchor.constraint(equalTo: centerXAnchor),
            hints.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    var onCreate: (() -> Void)?
    private var archiveHint: Bool?
    private var waiting = false

    override func hitTest(_ point: NSPoint) -> NSView? {
        super.hitTest(point) as? NSButton
    }

    @objc private func createSpace() { onCreate?() }

    func showNoSpaces(archive: Bool?, waiting: Bool, bindings: [KeyBinding]) {
        guard archive != archiveHint || waiting != self.waiting else { return }
        archiveHint = archive
        self.waiting = waiting
        update(bindings: bindings)
    }

    func update(bindings: [KeyBinding]) {
        for row in hints.arrangedSubviews { row.removeFromSuperview() }
        if let archiveHint {
            let title = NSTextField(labelWithString: waiting ? "Waiting for sync" : "No spaces")
            title.font = .systemFont(ofSize: 20, weight: .semibold)
            title.setAccessibilityElement(true)
            title.setAccessibilityLabel(title.stringValue)
            hints.addArrangedSubview(title)
            var lines = [waiting ? "Your spaces will appear when this Mac finishes syncing." : "Create a space to open tabs."]
            if archiveHint && !waiting {
                lines.append("Your tabs are kept. After you create a space, restore them from Library › Archive.")
            }
            for line in lines {
                let label = NSTextField(wrappingLabelWithString: line)
                label.alignment = .center
                label.setAccessibilityElement(true)
                label.setAccessibilityLabel(line)
                label.textColor = .secondaryLabelColor
                label.preferredMaxLayoutWidth = 360
                hints.addArrangedSubview(label)
                label.widthAnchor.constraint(lessThanOrEqualTo: widthAnchor, constant: -32).isActive = true
            }
            if waiting { return }
            let button = NewSpaceButton(title: "New Space…", target: self, action: #selector(createSpace))
            button.isBordered = false
            button.font = .systemFont(ofSize: 14, weight: .semibold)
            button.contentTintColor = .white
            button.setAccessibilityElement(true)
            button.setAccessibilityLabel(button.title)
            button.keyEquivalent = "\r"
            hints.addArrangedSubview(button)
            button.widthAnchor.constraint(greaterThanOrEqualToConstant: 142).isActive = true
            button.heightAnchor.constraint(equalToConstant: SidebarMetrics.createSpaceButtonHeight).isActive = true
            return
        }
        for (command, title) in [("new_tab", "New Tab"), ("toggle_library", "Open Library")] {
            guard let key = bindings.first(where: { $0.command == command })?.key else { continue }
            let symbols = SidebarTooltip.caps(for: key)
            let caps = NSStackView(views: symbols.map { glyph in
                let cap = TooltipKeycap(glyph, modifier: [])
                cap.widthAnchor.constraint(equalToConstant: max(TooltipKeycap.size, cap.intrinsicContentSize.width + 6)).isActive = true
                cap.heightAnchor.constraint(equalToConstant: TooltipKeycap.size).isActive = true
                return cap
            })
            caps.spacing = TooltipKeycap.gap
            let label = NSTextField(labelWithString: title)
            label.font = .systemFont(ofSize: Self.labelSize)
            label.textColor = .secondaryLabelColor
            label.setAccessibilityLabel("\(title), \(symbols.joined())")
            let row = NSStackView(views: [caps, label])
            row.alignment = .centerY
            row.spacing = Self.hintGap
            hints.addArrangedSubview(row)
        }
    }
}

private final class NewSpaceButton: NSButton {
    override func draw(_ dirtyRect: NSRect) {
        NSColor.systemBlue.withAlphaComponent(isHighlighted ? 0.75 : 1).setFill()
        NSBezierPath(roundedRect: bounds, xRadius: 10, yRadius: 10).fill()
        super.draw(dirtyRect)
    }
}
