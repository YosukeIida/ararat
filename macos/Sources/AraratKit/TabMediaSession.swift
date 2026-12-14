public struct TabMediaSession: Equatable {
    public let live: String
    public let item: String?
    public let generation: UInt64
    public let order: UInt64
    public let controllable: Bool
    public let playing: Bool
    public let audible: Bool
    public let muted: Bool
    public let previous: Bool
    public let next: Bool
    public let title: String
    public let artwork: [String]
    public let canEnterPiP: Bool
    public let inPiP: Bool
    public let visible: Bool

    init?(_ row: [String: Any]) {
        guard let live = row["live"] as? String, !live.isEmpty,
              let generation = row["generation"] as? UInt64, let order = row["order"] as? UInt64,
              let controllable = row["controllable"] as? Bool, let playing = row["playing"] as? Bool, let audible = row["audible"] as? Bool,
              let muted = row["muted"] as? Bool, let visible = row["visible"] as? Bool,
              let canEnterPiP = row["canEnterPiP"] as? Bool, let inPiP = row["inPiP"] as? Bool,
              let previous = row["previous"] as? Bool, let next = row["next"] as? Bool,
              let title = row["title"] as? String, let artwork = row["artwork"] as? [String] else { return nil }
        self.live = live
        item = row["item"] as? String
        self.generation = generation
        self.order = order
        self.controllable = controllable
        self.playing = playing
        self.audible = audible
        self.muted = muted
        self.previous = previous
        self.next = next
        self.canEnterPiP = canEnterPiP
        self.inPiP = inPiP
        self.visible = visible
        self.title = title
        self.artwork = artwork
    }
}
