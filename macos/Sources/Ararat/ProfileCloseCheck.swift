enum ProfileCloseCheck {
    static func canLeaveProfile(item: String, selected: String?, active: String?, pending: Bool) -> Bool {
        !pending && selected == item && active == item
    }

    static func splitTabsReady(_ items: [String?], originals: [String: String]) -> Bool {
        guard let first = originals["Default"], let prompt = originals["Profile 1"] else { return false }
        let live = Set(items.compactMap { $0 })
        return items.count == 4 && live.count == 4 && live == [first, prompt, "close-split-a", "close-split-b"]
    }

    static func restorationReady(selected: String?, active: String?,
                                 request: (command: String?, resolved: Bool, activated: Bool)?) -> Bool {
        guard selected != nil, selected == active else { return false }
        // Why not require a request: the transaction callback clears it after completion.
        return request.map { $0.resolved && $0.activated } ?? true
    }
}
