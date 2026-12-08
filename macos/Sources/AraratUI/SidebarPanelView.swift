import AppKit
import AraratKit

@MainActor
final class SidebarPanelView: NSView {
    static let defaultDarkBackground = NSColor(srgbRed: 22.0 / 255, green: 15.0 / 255, blue: 31.0 / 255, alpha: 1)
    let vibrancy = NSVisualEffectView()
    let coating = NSView()
    let gradient = CAGradientLayer()
    let grain = CALayer()
    private var glass: NSView?
    private var source: Look?
    private var destination: Look?
    private var fraction = 0.0
    private var drawnColors: [NSColor] = []
    // shortcut: estimate the material with the window color until AppKit exposes its rendered color.
    private var backdropBase = NSColor.clear
    var reduceTransparency: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency }
    var systemAppearance: () -> NSAppearance = { NSApp.effectiveAppearance }
    var inactive = false { didSet { if oldValue != inactive { renderLook() } } }
    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        vibrancy.material = .sidebar
        vibrancy.blendingMode = .behindWindow
        vibrancy.state = .active
        addSubview(vibrancy)
        coating.wantsLayer = true
        coating.layer?.addSublayer(gradient)
        coating.layer?.addSublayer(grain)
        gradient.startPoint = CGPoint(x: 0.5, y: 1)
        gradient.endPoint = CGPoint(x: 0.5, y: 0)
        gradient.locations = [0, 0.5, 1]
        for layer in [gradient, grain] { layer.actions = ["bounds": NSNull(), "position": NSNull()] }
        updateGrainScale()
        addSubview(coating)
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(accessibilityChanged),
            name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
        updateLook(nil, nil, fraction: 0)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    isolated deinit { NSWorkspace.shared.notificationCenter.removeObserver(self) }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let hit = super.hitTest(point) else { return nil }
        if hit === coating || hit === vibrancy || hit === glass { return self }
        return hit
    }

    override func layout() {
        super.layout()
        vibrancy.frame = bounds
        glass?.frame = bounds
        coating.frame = bounds
        gradient.frame = coating.bounds
        grain.frame = coating.bounds
        if #available(macOS 26.0, *), let glass = glass as? NSGlassEffectView {
            glass.cornerRadius = layer?.cornerRadius ?? 0
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        updateGrainScale()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        updateGrainScale()
    }

    private func updateGrainScale() {
        let scale = window?.backingScaleFactor ?? 1
        grain.contentsScale = scale
        grain.backgroundColor = NSColor(patternImage: LookGrainTile.tile(pointSize: LookGrainTile.pointSize, scale: scale)).cgColor
    }

    func updateLook(_ source: Look?, _ destination: Look?, fraction: Double, sampling: Bool = false) {
        let fraction = min(1, max(0, fraction))
        // Why not skip explicit updates: they also recolor newly laid out rows and previews.
        if sampling, self.source == source, self.destination == destination,
           source == destination || self.fraction == fraction { return }
        self.source = source
        self.destination = destination
        self.fraction = fraction
        renderLook()
    }

    func setCheckReduceTransparency(_ reduced: Bool) {
        reduceTransparency = { reduced }
        renderLook()
    }

    /// The colour layer's first drawn colour, for the checks' wait conditions.
    var checkDrawnColor: NSColor? { coating.isHidden ? nil : drawnColors.first }

    @objc nonisolated private func accessibilityChanged() {
        Task { @MainActor [weak self] in self?.renderLook() }
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        renderLook()
    }

    private func renderLook() {
        let chosen = fraction < 0.5 ? source : destination
        let hasLook = (source != nil && fraction < 1) || (destination != nil && fraction > 0)
        let mode = chosen?.appearance ?? .auto
        let backgroundAppearance = mode == .auto ? systemAppearance() : NSAppearance(named: mode == .dark ? .darkAqua : .aqua)!
        let base = Self.windowColor(in: backgroundAppearance)
        let unthemed = effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            ? Self.defaultDarkBackground : NSColor.clear
        let reduced = reduceTransparency()
        let average = Self.mix(source == nil ? unthemed : Self.average(source),
                               destination == nil ? unthemed : Self.average(destination),
                               fraction: fraction, base: base)
        let colors = inactive ? [average, average, average] : [0.0, 0.5, 1.0].map { position in
            Self.mix(source == nil ? unthemed : Self.sample(source, at: position),
                     destination == nil ? unthemed : Self.sample(destination, at: position),
                     fraction: fraction, base: nil)
        }
        drawnColors = colors
        let dark: Bool
        switch mode {
        case .dark: dark = true
        case .light: dark = false
        case .auto: dark = Self.usesLightText(average)
        }
        // Why not force Auto's backdrop appearance: its vibrancy must keep following the system.
        vibrancy.appearance = mode == .auto ? nil : backgroundAppearance
        let textAppearance = hasLook ? NSAppearance(named: dark ? .darkAqua : .aqua) : nil
        for view in subviews where view !== vibrancy && view !== coating && view !== glass {
            if view.appearance != textAppearance { view.appearance = textAppearance }
        }
        let useGlass = chosen?.glass == true && !reduced && !inactive
        if #available(macOS 26.0, *) {
            if useGlass && glass == nil {
                let effect = NSGlassEffectView()
                effect.style = .regular
                effect.contentView = NSView()
                addSubview(effect, positioned: .above, relativeTo: vibrancy)
                glass = effect
                needsLayout = true
            }
            glass?.isHidden = !useGlass
            glass?.appearance = mode == .auto ? nil : backgroundAppearance
            vibrancy.isHidden = useGlass || inactive
        } else { vibrancy.isHidden = inactive }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if colors.dropFirst().allSatisfy({ $0 == colors[0] }) {
            gradient.colors = nil
            gradient.backgroundColor = colors[0].cgColor
        } else {
            gradient.backgroundColor = nil
            gradient.colors = colors.map(\.cgColor)
        }
        grain.opacity = inactive ? 0 : Float((source?.grain ?? 0) * (1 - fraction) + (destination?.grain ?? 0) * fraction)
        coating.isHidden = !inactive && !hasLook && unthemed.alphaComponent == 0
        CATransaction.commit()
        backdropBase = base
        for case let sidebar as SidebarView in subviews {
            sidebar.refreshRowColors()
            sidebar.refreshAccentColors()
        }
    }

    static func backdrop(behind view: NSView, overlaidBy fill: CGColor? = nil) -> NSColor? {
        let panel = view.superview.flatMap {
            sequence(first: $0, next: \.superview).first { $0 is SidebarPanelView } as? SidebarPanelView
        }
        guard let backdrop = panel?.rowBackdrop(behind: view) else { return nil }
        guard let fill = fill.flatMap(NSColor.init(cgColor:)) else { return backdrop }
        return mix(fill, fill, fraction: 0, base: backdrop)
    }

    func rowBackdrop(behind row: NSView) -> NSColor {
        guard !coating.isHidden, drawnColors.count == 3 else { return backdropBase }
        let point = convert(NSPoint(x: row.bounds.midX, y: row.bounds.midY), from: row)
        let position = bounds.height > 0 ? min(1, max(0, (bounds.maxY - point.y) / bounds.height)) : 0.5
        let lower = position < 0.5 ? 0 : 1
        return Self.mix(drawnColors[lower], drawnColors[lower + 1],
                        fraction: 2 * position - Double(lower), base: backdropBase)
    }

    static func windowColor(in appearance: NSAppearance) -> NSColor {
        var color = NSColor.white
        appearance.performAsCurrentDrawingAppearance { color = NSColor.windowBackgroundColor.usingColorSpace(.sRGB)! }
        return color
    }

    static func average(_ look: Look?) -> NSColor {
        mix(sample(look, at: 0.25), sample(look, at: 0.75), fraction: 0.5, base: nil)
    }

    static func sample(_ look: Look?, at position: Double) -> NSColor {
        guard let look, !look.colors.isEmpty else { return .clear }
        let location = min(1, max(0, position)) * Double(look.colors.count - 1)
        let index = min(look.colors.count - 1, Int(location))
        let next = min(look.colors.count - 1, index + 1)
        let t = location - Double(index)
        let a = look.colors[index], b = look.colors[next]
        return NSColor(srgbRed: a.red + (b.red - a.red) * t, green: a.green + (b.green - a.green) * t,
                       blue: a.blue + (b.blue - a.blue) * t, alpha: look.opacity)
    }

    static func mix(_ a: NSColor, _ b: NSColor, fraction: Double, base: NSColor?) -> NSColor {
        let a = a.usingColorSpace(.sRGB)!, b = b.usingColorSpace(.sRGB)!
        let alpha = a.alphaComponent * (1 - fraction) + b.alphaComponent * fraction
        let under = base?.usingColorSpace(.sRGB)
        let outputAlpha = under == nil ? alpha : 1
        func channel(_ av: CGFloat, _ bv: CGFloat, _ background: CGFloat) -> CGFloat {
            let value = av * a.alphaComponent * (1 - fraction) + bv * b.alphaComponent * fraction + background * (1 - alpha)
            return outputAlpha > 0 ? value / outputAlpha : 0
        }
        return NSColor(srgbRed: channel(a.redComponent, b.redComponent, under?.redComponent ?? 0),
                       green: channel(a.greenComponent, b.greenComponent, under?.greenComponent ?? 0),
                       blue: channel(a.blueComponent, b.blueComponent, under?.blueComponent ?? 0), alpha: outputAlpha)
    }

    static func usesLightText(_ color: NSColor) -> Bool {
        let c = color.usingColorSpace(.sRGB)!
        func linear(_ v: CGFloat) -> CGFloat { v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
        return 0.2126 * linear(c.redComponent) + 0.7152 * linear(c.greenComponent) + 0.0722 * linear(c.blueComponent) < 0.179
    }
}
