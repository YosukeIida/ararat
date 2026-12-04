import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

@MainActor
final class SidebarFaviconCache {
    typealias Request = (_ url: String, _ completion: @escaping (NSImage?) -> Void) -> Bool

    private enum Entry {
        case pending(UUID)
        case resolved(NSImage?)
    }

    private var profile: String?
    private var entries: [String: Entry] = [:]
    private var unloadedItems: [String: String] = [:]

    func useProfile(_ profile: String?) {
        guard self.profile != profile else { return }
        reset()
        self.profile = profile
    }

    func reset() {
        profile = nil
        entries.removeAll()
        unloadedItems.removeAll()
    }

    @discardableResult
    func invalidateMisses(forHosts hosts: Set<String>) -> Bool {
        let previousCount = entries.count
        entries = entries.filter { url, entry in
            if case .resolved(_?) = entry { return true }
            guard let host = URL(string: url)?.host(percentEncoded: false) else { return true }
            return !hosts.contains(host.lowercased())
        }
        return entries.count != previousCount
    }

    func images(existing: [Row], shown: [Row], live: [String: NSImage?],
                switcher: [String: String] = [:],
                request: Request,
                changed: @escaping () -> Void) -> [String: NSImage] {
        var images = live.compactMapValues { $0 }
        guard profile != nil else { return images }

        for row in existing where !row.unloaded || live[row.id] != nil {
            guard let url = unloadedItems[row.id], case .resolved(nil)? = entries[url] else { continue }
            entries.removeValue(forKey: url)
        }
        unloadedItems.removeAll(keepingCapacity: true)
        for (item, url) in switcher where live[item] == nil { unloadedItems[item] = url }
        for row in existing where row.unloaded && live[row.id] == nil {
            unloadedItems[row.id] = row.url
        }
        let urls = Set(unloadedItems.values)
        entries = entries.filter { urls.contains($0.key) }

        let visible = shown.compactMap { row in row.url.map { (row.id, $0) } }
        let requested = (visible + Array(switcher)).compactMap { item, url in
            unloadedItems[item] == url ? url : nil
        }
        load(requested, request: request, changed: changed)
        for (id, url) in unloadedItems {
            if case .resolved(let image?)? = entries[url] { images[id] = image }
        }
        return images
    }

    func pageImages(urls: Set<String>, request: Request, changed: @escaping () -> Void) -> [String: NSImage] {
        entries = entries.filter { urls.contains($0.key) }
        load(urls, request: request, changed: changed)
        return entries.compactMapValues { entry in
            if case .resolved(let image) = entry { return image }
            return nil
        }
    }

    private func load(_ urls: some Sequence<String>, request: Request, changed: @escaping () -> Void) {
        var seen: Set<String> = []
        for url in urls where entries[url] == nil && seen.insert(url).inserted {
            let token = UUID()
            entries[url] = .pending(token)
            let accepted = request(url) { [weak self] image in
                guard let self, case .pending(token)? = self.entries[url] else { return }
                self.entries[url] = .resolved(image)
                if image != nil { changed() }
            }
            if !accepted { entries.removeValue(forKey: url) }
        }
    }
}

extension CommandBarPresenter {
    func connectFavicons(to host: any ARWindowHostAPI, profile: String, spaceProfile: @escaping (String) -> String? = { _ in nil }) {
        guard !host.isPrivateWindow() else { return }
        // Keep the bar's changing URL set from evicting the sidebar's entries.
        var caches: [String: SidebarFaviconCache] = [:]
        view.faviconImages = { [weak host] rows, changed in
            guard let host else { return [:] }
            var pages: [String: [(index: Int, url: String)]] = [:]
            for (index, row) in rows.enumerated() {
                switch row.target {
                case .tab(_, let space):
                    let directory = space == nil ? profile : space.flatMap(spaceProfile)
                    if let directory, let url = row.url { pages[directory, default: []].append((index, url)) }
                case .openUrl(let url), .history(let url):
                    pages[profile, default: []].append((index, url))
                default: break
                }
            }
            caches = caches.filter { pages[$0.key] != nil }
            var images: [Int: NSImage] = [:]
            for (directory, items) in pages {
                let cache = caches[directory] ?? SidebarFaviconCache()
                caches[directory] = cache
                let found = cache.pageImages(urls: Set(items.map(\.url)), request: { url, completion in
                    host.favicon(forPageURL: url, profileDirectory: directory, completion: completion)
                }, changed: changed)
                for item in items { images[item.index] = found[item.url] }
            }
            return images
        }
        faviconStoreChanged = { [weak view] directory, hosts in
            guard caches[directory]?.invalidateMisses(forHosts: hosts) == true else { return }
            view?.sync()
        }
    }
}
