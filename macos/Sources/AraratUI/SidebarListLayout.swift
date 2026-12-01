import AppKit
import AraratKit

@MainActor
struct SidebarListLayout {
    enum Item {
        case row(Row, pinned: Bool)
        case divider
        case newTab
    }

    struct Entry {
        let item: Item
        let minY: CGFloat
        let height: CGFloat

        var maxY: CGFloat { minY + height }

        func frame(width: CGFloat) -> CGRect {
            CGRect(x: 0, y: minY, width: width, height: height)
        }
    }

    let entries: [Entry]
    let rowIndices: [String: Int]
    let height: CGFloat

    init(pinned: [Row] = [], today: [Row] = [], showNewTab: Bool = false) {
        let byID = Dictionary((pinned + today).map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        var entries: [Entry] = []
        var indices: [String: Int] = [:]
        var y: CGFloat = 0
        func append(_ item: Item, height: CGFloat) {
            entries.append(Entry(item: item, minY: y, height: height))
            y += height
        }
        func append(_ row: Row, pinned: Bool) {
            var parent = row.parentId
            while let ancestor = byID[parent] {
                if ancestor.kind == .split { return }
                parent = ancestor.parentId
            }
            indices[row.id] = entries.count
            append(.row(row, pinned: pinned), height: row.kind == .noTabs ? SidebarMetrics.noTabsRowHeight : SidebarMetrics.rowHeight)
        }
        for row in pinned { append(row, pinned: true) }
        if !today.isEmpty { append(.divider, height: SidebarMetrics.todayDividerHeight) }
        if showNewTab { append(.newTab, height: SidebarMetrics.newTabRowHeight) }
        for row in today { append(row, pinned: false) }
        self.entries = entries
        rowIndices = indices
        height = y
    }

    func visibleRange(origin: CGFloat, height viewportHeight: CGFloat) -> Range<Int> {
        let top = min(max(0, origin), max(0, height - viewportHeight))
        let overscan = 2 * SidebarMetrics.rowHeight
        let start = firstEntry { $0.maxY > top - overscan }
        let end = firstEntry { $0.minY >= top + viewportHeight + overscan }
        return start..<end
    }

    private func firstEntry(matching condition: (Entry) -> Bool) -> Int {
        var lower = 0
        var upper = entries.count
        while lower < upper {
            let middle = lower + (upper - lower) / 2
            if condition(entries[middle]) { upper = middle }
            else { lower = middle + 1 }
        }
        return lower
    }
}

@MainActor
final class SidebarRowList: NSStackView {
    var allAccessibilityChildren: (() -> [Any])?

    override func accessibilityChildren() -> [Any]? {
        allAccessibilityChildren?() ?? super.accessibilityChildren()
    }
}

@MainActor
final class SidebarOffscreenRow: NSAccessibilityElement {
    nonisolated private static let scrollToVisible = NSAccessibility.Action(rawValue: "AXScrollToVisible")
    nonisolated private let activate: (@MainActor @Sendable () -> Bool)?
    nonisolated private let reveal: @MainActor @Sendable () -> Bool

    init(reveal: @escaping @MainActor @Sendable () -> Bool, activate: (@MainActor @Sendable () -> Bool)?) {
        self.reveal = reveal
        self.activate = activate
        super.init()
    }

    override nonisolated func accessibilityPerformPress() -> Bool {
        guard let activate else { return false }
        return accessibilityScrollToVisible() && MainActor.assumeIsolated(activate)
    }

    @objc nonisolated func accessibilityScrollToVisible() -> Bool {
        MainActor.assumeIsolated(reveal)
    }

    override nonisolated func accessibilityActionNames() -> [NSAccessibility.Action] {
        activate == nil ? [Self.scrollToVisible] : [Self.scrollToVisible, .press]
    }

    override nonisolated func accessibilityPerformAction(_ action: NSAccessibility.Action) {
        switch action {
        case Self.scrollToVisible:
            _ = accessibilityScrollToVisible()
        case .press:
            _ = accessibilityPerformPress()
        default: break
        }
    }
}
