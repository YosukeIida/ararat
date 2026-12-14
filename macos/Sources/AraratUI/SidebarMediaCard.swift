import AppKit
import AraratEngineAPI
import AraratKit

@MainActor
public final class SidebarMediaCard: NSView {
    public private(set) var source: TabMediaSession?
    public var onReveal: ((TabMediaSession) -> Void)?
    public var onAction: ((ARTabMediaAction, TabMediaSession) -> Void)?
    public var onDismiss: (() -> Void)?
    private var selection = MediaCardSelection()
    private let heading = SidebarDockButton()
    private let popOut = SidebarDockButton()
    private let close = SidebarDockButton()
    private let favicon = NSImageView()
    private let previous = SidebarDockButton()
    private let playback = SidebarDockButton()
    private let next = SidebarDockButton()
    private let mute = SidebarDockButton()

    public override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        identifier = .init("sidebar-media")
        isHidden = true
        wantsLayer = true
        layer?.cornerRadius = 8
        setAccessibilityElement(false)
        for (button, label, symbol) in [
            (heading, "Show source tab", ""), (popOut, "Picture in Picture", "pip.enter"),
            (close, "Hide media player", "xmark"), (previous, "Previous track", "backward.end.fill"),
            (playback, "Pause", "pause.fill"), (next, "Next track", "forward.end.fill"),
            (mute, "Mute tab", "speaker.wave.2.fill")
        ] {
            button.title = ""
            button.isBordered = false
            button.setButtonType(.momentaryPushIn)
            button.setAccessibilityLabel(label)
            button.toolTip = label
            button.target = self
            button.action = #selector(press(_:))
            if !symbol.isEmpty {
                button.imagePosition = .imageOnly
                button.image = Self.symbol(symbol)
            }
        }
        heading.font = .systemFont(ofSize: 12, weight: .medium)
        heading.alignment = .left
        heading.cell?.lineBreakMode = .byTruncatingTail
        heading.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        favicon.imageScaling = .scaleProportionallyDown
        favicon.setAccessibilityElement(false)
        let top = NSStackView(views: [heading, popOut, close])
        top.distribution = .fill
        let bottom = NSStackView(views: [favicon, previous, playback, next, mute])
        bottom.distribution = .fillEqually
        for row in [top, bottom] {
            row.orientation = .horizontal
            row.alignment = .centerY
            row.spacing = 2
            for control in row.arrangedSubviews {
                control.heightAnchor.constraint(equalTo: row.heightAnchor).isActive = true
            }
            row.translatesAutoresizingMaskIntoConstraints = false
            addSubview(row)
            NSLayoutConstraint.activate([
                row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6),
                row.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
                row.heightAnchor.constraint(equalToConstant: 24)
            ])
        }
        for button in [popOut, close] { button.widthAnchor.constraint(equalToConstant: 22).isActive = true }
        top.topAnchor.constraint(equalTo: topAnchor, constant: 3).isActive = true
        bottom.topAnchor.constraint(equalTo: top.bottomAnchor, constant: 2).isActive = true
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    public override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: 56) }

    public override func updateLayer() { layer?.backgroundColor = NSColor.controlBackgroundColor.cgColor }
    public override var wantsUpdateLayer: Bool { true }

    private static func symbol(_ name: String) -> NSImage? {
        NSImage(systemSymbolName: name, accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 12, weight: .medium))
    }

    public func update(_ sessions: [TabMediaSession], tabs: [any ARTabAPI]) {
        selection.retainTabs(Set(tabs.map(\.liveId)))
        source = selection.candidate(in: sessions)
        guard let source, let tab = tabs.first(where: { $0.liveId == source.live && $0.itemId == source.item }) else {
            self.source = nil
            isHidden = true
            return
        }
        let title = [source.title, tab.title, URL(string: tab.url)?.host ?? "", tab.url]
            .first { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty } ?? "Media"
        heading.title = title
        heading.setAccessibilityLabel("Show source tab, " + title)
        heading.toolTip = title
        let icon = tab.favicon ?? Self.symbol("globe")
        favicon.image = icon.map { image in
            let copy = image.copy() as! NSImage
            copy.size = NSSize(width: 16, height: 16)
            return copy
        }
        popOut.isEnabled = source.canEnterPiP && !source.inPiP
        previous.isEnabled = source.previous
        next.isEnabled = source.next
        playback.isEnabled = source.controllable
        playback.image = Self.symbol(source.playing ? "pause.fill" : "play.fill")
        playback.toolTip = source.playing ? "Pause" : "Play"
        playback.setAccessibilityLabel(playback.toolTip)
        mute.image = Self.symbol(source.muted ? "speaker.slash.fill" : "speaker.wave.2.fill")
        mute.toolTip = source.muted ? "Unmute tab" : "Mute tab"
        mute.setAccessibilityLabel(mute.toolTip)
        isHidden = false
    }

    @objc private func press(_ sender: NSButton) {
        guard let source, sender.isEnabled else { return }
        switch sender {
        case heading: onReveal?(source)
        case close: selection.dismiss(source); onDismiss?()
        case popOut: onAction?(.enterPiP, source)
        case previous: onAction?(.previous, source)
        case playback: onAction?(source.playing ? .pause : .play, source)
        case next: onAction?(.next, source)
        case mute: onAction?(source.muted ? .unmute : .mute, source)
        default: break
        }
    }
}
