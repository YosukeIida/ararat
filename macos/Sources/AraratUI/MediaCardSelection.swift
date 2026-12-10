import AraratKit

struct MediaCardSelection {
    private var dismissed: [String: (generation: UInt64, order: UInt64)] = [:]

    mutating func dismiss(_ source: TabMediaSession) {
        dismissed[source.live] = (source.generation, source.order)
    }

    mutating func retainTabs(_ live: Set<String>) {
        dismissed = dismissed.filter { live.contains($0.key) }
    }

    func candidate(in sessions: [TabMediaSession]) -> TabMediaSession? {
        sessions.filter { source in
            guard !source.visible, source.item != nil else { return false }
            guard let hidden = dismissed[source.live] else { return true }
            return hidden != (source.generation, source.order)
        }.min {
            if $0.playing != $1.playing { return $0.playing }
            if $0.order != $1.order { return $0.order > $1.order }
            return $0.live < $1.live
        }
    }
}
