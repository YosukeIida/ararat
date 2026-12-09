enum PeekActivation {
    case primaryClick
    case shiftClick
    case contextMenu
}

enum PeekRoute: Equatable {
    case chromium
    case preview(recordHistory: Bool)

    static func link(activation: PeekActivation, pinnedOrFavorite: Bool, crossSite: Bool,
                     shiftEnabled: Bool, automaticEnabled: Bool, privateWindow: Bool) -> Self {
        switch activation {
        case .primaryClick:
            guard automaticEnabled, pinnedOrFavorite, crossSite else { return .chromium }
        case .shiftClick:
            guard shiftEnabled else { return .chromium }
        case .contextMenu:
            break
        }
        return .preview(recordHistory: !privateWindow)
    }
}

struct PeekModel<Preview: AnyObject> {
    private var previews: [String: Preview] = [:]
    private weak var promoting: Preview?

    func preview(for source: String?) -> Preview? {
        source.flatMap { previews[$0] }
    }

    mutating func retain(_ preview: Preview, for source: String) -> Bool {
        guard previews[source] == nil else { return false }
        previews[source] = preview
        return true
    }

    mutating func discard(where shouldDiscard: (Preview) -> Bool) {
        previews = previews.filter { !shouldDiscard($0.value) }
    }

    mutating func dismiss(from source: String, preview: Preview) -> Bool {
        guard preview !== promoting, previews[source] === preview else { return false }
        previews.removeValue(forKey: source)
        return true
    }

    mutating func beginPromotion(from source: String) -> Preview? {
        guard promoting == nil, let preview = previews[source] else { return nil }
        promoting = preview
        return preview
    }

    func isPromoting(_ preview: Preview) -> Bool { promoting === preview }

    func canPromote(_ preview: Preview, from source: String, activeSource: String?) -> Bool {
        source == activeSource && promoting === preview && previews[source] === preview
    }

    mutating func finishPromotion(_ preview: Preview, from source: String, inserted: Bool) {
        guard promoting === preview else { return }
        promoting = nil
        if inserted, previews[source] === preview { previews.removeValue(forKey: source) }
    }
}
