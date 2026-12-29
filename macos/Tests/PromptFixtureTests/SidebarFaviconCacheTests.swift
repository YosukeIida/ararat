import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI
import ObjectiveC.runtime
import Testing
@testable import Ararat

@MainActor
private final class FaviconRequests {
    let cache = SidebarFaviconCache()
    var urls: [String] = []
    var replies: [(NSImage?) -> Void] = []
    var available = true
    var changes = 0

    init(profile: String? = "Default") {
        cache.useProfile(profile)
    }

    func images(_ existing: [Row], shown: [Row]? = nil, live: [String: NSImage?] = [:]) -> [String: NSImage] {
        cache.images(existing: existing, shown: shown ?? existing, live: live, request: { url, reply in
            self.urls.append(url)
            guard self.available else { return false }
            self.replies.append(reply)
            return true
        }, changed: { [weak self] in self?.changes += 1 })
    }
}

@MainActor
private final class FaviconHost: NSObject {
    var urls: [String] = []
    var profiles: [String] = []
    var tabReads = 0
    var privateWindow = false
    var deferReplies = false
    var replies: [(NSImage?) -> Void] = []

    @objc func isClosing() -> Bool { false }
    @objc func isClosingAll() -> Bool { false }
    @objc func isPrivateWindow() -> Bool { privateWindow }
    @objc func tabs() -> [Any] { tabReads += 1; return [] }

    @objc(faviconForPageURL:profileDirectory:completion:)
    func favicon(_ url: String, profile: String, completion: @escaping (NSImage?) -> Void) -> Bool {
        urls.append(url)
        profiles.append(profile)
        if deferReplies { replies.append(completion) }
        else { completion(nil) }
        return true
    }
}

@MainActor
private final class CommandFaviconStore: CommandBarStore {
    var rows: [Suggestion] = []

    func query(_ text: String, history: [HistoryEntry]) -> CommandBarResult {
        CommandBarResult(rows: rows, privateWindow: false)
    }

    func searchTerms(_ text: String) -> String { text }
}

@MainActor
private func commandFaviconImages(_ presenter: CommandBarPresenter) -> [NSImageView] {
    presenter.view.subviews.filter { !$0.isHidden }.compactMap { row in
        row.subviews.compactMap { $0 as? NSImageView }.first { $0.identifier?.rawValue == "command-result-icon" }
    }
}

private func commandFaviconRow(_ target: SuggestionTarget, url: String? = nil) -> Suggestion {
    Suggestion(title: "Result", subtitle: "", url: url, key: nil, target: target, score: 0)
}

private func faviconRow(_ id: String = "item", _ url: String = "https://example.test/", parent: String = "") -> Row {
    Row(folderHasTabs: false, parentId: parent, siblingIndex: 0, collapsed: false, id: id, title: id,
        url: url, depth: 0, kind: .tab, unloaded: true, lastSelectedAt: nil)
}

@Suite @MainActor
struct SidebarFaviconCacheTests {
    @Test func todayMenuIncludesTheLastActionAndChecksItsAvailability() {
        let items = ["Copy Link", "Share", "Rename…", "Duplicate", "Add Split View", "Move to",
                     "Archive Tab", "Archive Tabs Below"]
        #expect(SidebarCheck.todayMenu(items, belowEnabled: true, hasRowsBelow: true))
        #expect(SidebarCheck.todayMenu(items, belowEnabled: false, hasRowsBelow: false))
        #expect(!SidebarCheck.todayMenu(items, belowEnabled: false, hasRowsBelow: true))
        #expect(!SidebarCheck.todayMenu(Array(items.dropLast()), belowEnabled: false, hasRowsBelow: false))
    }

    @Test func favoriteKeepsItsSavedIdentityAcrossLoading() {
        let favorite = SidebarCheck.Favorite(id: "copy", parent: "favorites", url: "http://localhost/switcher/red?favicon")
        var row = faviconRow(favorite.id, favorite.url, parent: favorite.parent)
        func saved() -> Bool {
            favorite.matches(row, loaded: false, selected: false, native: false, owned: false)
        }
        #expect(saved())
        #expect(!favorite.matches(row, loaded: false, selected: true, native: false, owned: false))
        #expect(!favorite.matches(row, loaded: false, selected: false, native: true, owned: false))
        #expect(!favorite.matches(row, loaded: false, selected: false, native: false, owned: true))
        row.id = "source"
        #expect(!saved())
        row.id = favorite.id
        row.parentId = "today"
        #expect(!saved())
        row.parentId = favorite.parent
        row.url = "http://127.0.0.1/switcher/red?favicon"
        #expect(!saved())
        row.url = favorite.url
        row.unloaded = false
        #expect(!saved())
        #expect(favorite.matches(row, loaded: true, selected: true, native: true, owned: true))
        #expect(favorite.matches(row, loaded: true, selected: false, native: true, owned: true))
        #expect(!favorite.matches(row, loaded: true, selected: true, native: false, owned: true))
    }

    @Test func favoriteDropsItsIconAndClearsTheUnreadDotOnReselection() {
        typealias Stage = SidebarCheck.FavoriteStage
        #expect(Stage.saved.matches(favicon: true, unread: false))
        #expect(!Stage.saved.matches(favicon: false, unread: false))
        #expect(Stage.live.matches(favicon: true, unread: false))
        #expect(Stage.unread.matches(favicon: false, unread: true))
        #expect(!Stage.unread.matches(favicon: true, unread: true))
        #expect(!Stage.unread.matches(favicon: false, unread: false))
        #expect(Stage.read.matches(favicon: false, unread: false))
        #expect(!Stage.read.matches(favicon: false, unread: true))
    }

    @Test func onlySidebarScreenRequiresMenuAndFavoriteEvidence() {
        let base = SidebarCheck.conditionNames(mode: .rows, screen: false)
        let extra = ["today_menu", "favorite_saved", "favorite_live", "favorite_unread", "favorite_read", "capture"]
        #expect(Set(base).isDisjoint(with: extra))
        let previous = Dictionary(uniqueKeysWithValues: base.map { ($0, true) })
        #expect(SidebarCheck.conditionResults(previous, mode: .rows, screen: true).failed == extra)
    }

    @Test func unloadedSplitRequiresItsOwnTwoPanesInOrderWithoutLiveTabs() {
        var split = faviconRow("copy")
        split.kind = .split
        split.url = nil
        var red = faviconRow("left", "http://127.0.0.1/switcher/red?favicon", parent: split.id)
        let search = faviconRow("right", "http://localhost/search", parent: split.id)
        let ids = [split.id, red.id, search.id]
        let urls = [red, search].compactMap(\.url)
        func matches(live: Set<String> = []) -> Bool {
            SplitCommandsCheck.unloaded([split, red, search], ids: ids, urls: urls, live: live)
        }
        #expect(matches())
        #expect(!matches(live: [search.id]))
        split.unloaded = false
        #expect(!matches())
        split.unloaded = true
        red.unloaded = false
        #expect(!matches())
        red.unloaded = true
        red.parentId = "original"
        #expect(!matches())
        red.parentId = split.id
        red.url = search.url
        #expect(!matches())
    }

    @Test func splitFaviconRequiresYellowFixturePixels() throws {
        func icon(red: CGFloat, green: CGFloat) throws -> NSImage {
            let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
            let context = try #require(CGContext(data: nil, width: 16, height: 16, bitsPerComponent: 8, bytesPerRow: 64, space: space,
                                                 bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
            context.setFillColor(CGColor(srgbRed: red, green: green, blue: 0, alpha: 1))
            context.fill(CGRect(x: 0, y: 0, width: 16, height: 16))
            return NSImage(cgImage: try #require(context.makeImage()), size: NSSize(width: 16, height: 16))
        }
        #expect(try SplitCommandsCheck.yellow(icon(red: 1, green: 1)))
        #expect(try !SplitCommandsCheck.yellow(icon(red: 1, green: 0)))
        #expect(!SplitCommandsCheck.yellow(nil))
        let check = SplitCommandsCheck()
        let capture = "capture_unloaded-favicon"
        #expect((check.diagnostics(screen: true)["failed_conditions"] as? [String])?.contains(capture) == true)
        #expect((check.diagnostics(screen: false)["failed_conditions"] as? [String])?.contains(capture) == false)
    }

    @Test(arguments: [false, true])
    func commandBarLooksUpSiteRowsInTheirOwnProfiles(privateWindow: Bool) async throws {
        _ = NSApplication.shared
        class_addProtocol(FaviconHost.self, objc_getProtocol("ARWindowHostAPI")!)
        let host = FaviconHost()
        host.privateWindow = privateWindow
        host.deferReplies = true
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 600, height: 400),
                              styleMask: .titled, backing: .buffered, defer: false)
        let presenter = CommandBarPresenter(parent: window, visible: false, bindings: [], highlight: .clear)
        presenter.connectFavicons(to: try #require(host as? any ARWindowHostAPI), profile: "Default") {
            $0 == "work" ? "Work" : nil
        }
        let url = "https://shared.test/"
        let store = CommandFaviconStore()
        store.rows = [commandFaviconRow(.tab(id: "work-tab", spaceId: "work"), url: url),
                      commandFaviconRow(.openUrl(url: url)), commandFaviconRow(.history(url: url)),
                      commandFaviconRow(.search(url: url)), commandFaviconRow(.command(id: "reload"), url: url)]
        presenter.controller.open(mode: .newTab, prefill: "site", store: store)
        let icons = commandFaviconImages(presenter)
        try #require(icons.count == store.rows.count)
        let fallback = try icons.map { icon in try #require(icon.image) }
        if privateWindow {
            #expect(host.urls.isEmpty)
            return
        }
        #expect(host.urls == [url, url])
        #expect(host.profiles.sorted() == ["Default", "Work"])
        let work = NSImage(size: NSSize(width: 16, height: 16))
        let personal = NSImage(size: NSSize(width: 16, height: 16))
        for (profile, reply) in zip(host.profiles, host.replies) { reply(profile == "Work" ? work : personal) }
        await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }

        #expect(icons[0].image === work)
        #expect(icons[1].image === personal)
        #expect(icons[2].image === personal)
        for index in 3..<icons.count { #expect(icons[index].image === fallback[index]) }

        store.rows[4] = commandFaviconRow(.tab(id: "unknown-tab", spaceId: "unknown"), url: url)
        presenter.controller.update(query: "unknown space")
        #expect(host.urls == [url, url])
        #expect(icons[4].image != nil)
        #expect(icons[4].image !== personal && icons[4].image !== work)
    }

    @Test func commandBarDiscardsLateImagesWhenRowsAreReusedOrRemoved() async throws {
        _ = NSApplication.shared
        class_addProtocol(FaviconHost.self, objc_getProtocol("ARWindowHostAPI")!)
        let host = FaviconHost()
        host.deferReplies = true
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 600, height: 400),
                              styleMask: .titled, backing: .buffered, defer: false)
        let presenter = CommandBarPresenter(parent: window, visible: false, bindings: [], highlight: .clear)
        presenter.connectFavicons(to: try #require(host as? any ARWindowHostAPI), profile: "Default")
        let old = commandFaviconRow(.openUrl(url: "https://old.test/"))
        let new = commandFaviconRow(.openUrl(url: "https://new.test/"))
        let store = CommandFaviconStore()
        store.rows = [old]
        presenter.controller.open(mode: .newTab, prefill: "old", store: store)
        let oldReply = try #require(host.replies.first)
        store.rows = [new]
        presenter.controller.update(query: "new")
        let icon = try #require(commandFaviconImages(presenter).first)
        let fallback = try #require(icon.image)
        oldReply(NSImage(size: NSSize(width: 16, height: 16)))
        try #require(host.replies.count == 2)
        host.replies[1](nil)
        await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
        #expect(icon.image === fallback)
        presenter.view.sync()
        #expect(host.replies.count == 2)

        store.rows = []
        presenter.controller.update(query: "empty")
        #expect(commandFaviconImages(presenter).isEmpty)
        store.rows = [old]
        presenter.controller.update(query: "old")
        #expect(host.replies.count == 3)
        #expect(icon.image != nil)
    }

    @Test func commandBarDiscardsPendingFaviconsOnClose() async throws {
        _ = NSApplication.shared
        class_addProtocol(FaviconHost.self, objc_getProtocol("ARWindowHostAPI")!)
        let host = FaviconHost()
        host.deferReplies = true
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 600, height: 400),
                              styleMask: .titled, backing: .buffered, defer: false)
        let presenter = CommandBarPresenter(parent: window, visible: false, bindings: [], highlight: .clear)
        presenter.connectFavicons(to: try #require(host as? any ARWindowHostAPI), profile: "Default")
        let store = CommandFaviconStore()
        store.rows = [commandFaviconRow(.openUrl(url: "https://example.test/"))]
        presenter.controller.open(mode: .newTab, prefill: "example", store: store)
        let icon = try #require(commandFaviconImages(presenter).first)
        let fallback = try #require(icon.image)
        let oldReply = try #require(host.replies.first)

        presenter.close()
        oldReply(NSImage(size: NSSize(width: 16, height: 16)))
        presenter.controller.open(mode: .newTab, prefill: "example", store: store)

        try #require(host.replies.count == 2)
        #expect(icon.image === fallback)
        let fresh = NSImage(size: NSSize(width: 16, height: 16))
        host.replies[1](fresh)
        await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
        #expect(icon.image === fresh)
    }

    @Test func loadsPresentedRowsAndSharesTheirURL() {
        let requests = FaviconRequests()
        let row = faviconRow()
        let duplicate = faviconRow("other")
        let hidden = faviconRow("hidden", "https://hidden.test/")
        let existing = [row, duplicate, hidden]
        let shown = [row, duplicate]
        let icon = NSImage(size: NSSize(width: 16, height: 16))

        #expect(requests.images(existing, shown: shown).isEmpty)
        #expect(requests.images(existing, shown: shown).isEmpty)
        #expect(requests.urls == [row.url!])
        requests.replies[0](icon)
        let images = requests.images(existing, shown: shown)
        #expect(images[row.id] === icon)
        #expect(images[duplicate.id] === icon)
        #expect(images[hidden.id] == nil)
        #expect(requests.changes == 1)
    }

    @Test func returnsCachedIconsForNeighbourAndDeferredSpaceRows() throws {
        let requests = FaviconRequests()
        let current = faviconRow("current", "https://current.test/")
        let neighbour = faviconRow("neighbour", "https://neighbour.test/")
        let existing = [current, neighbour]
        let icon = NSImage(size: NSSize(width: 16, height: 16))

        _ = requests.images(existing, shown: [neighbour])
        let neighbourReply = try #require(requests.replies.first)
        neighbourReply(icon)
        _ = requests.images(existing, shown: [current])
        let currentReply = try #require(requests.replies.dropFirst().first)
        currentReply(nil)
        let urls = requests.urls

        #expect(requests.images(existing, shown: [current])[neighbour.id] === icon)
        #expect(requests.images(existing, shown: [])[neighbour.id] === icon)
        #expect(requests.urls == urls)
    }

    @Test func independentFavoriteGridsReuseSharedURLsAndIgnoreRemovedRows() throws {
        let requests = FaviconRequests()
        let work = faviconRow("work", parent: "work:favorites")
        let other = faviconRow("other", "https://other.test/", parent: "other:favorites")
        let sameURL = faviconRow("same-url", parent: "other:favorites")
        let icon = NSImage(size: NSSize(width: 16, height: 16))

        #expect(requests.images([work, other, sameURL], shown: [work]).isEmpty)
        let workReply = try #require(requests.replies.first)
        workReply(icon)
        let switched = requests.images([work, other, sameURL], shown: [other, sameURL])
        #expect(switched[sameURL.id] === icon)
        #expect(switched[other.id] == nil)
        #expect(requests.urls == [work.url!, other.url!])

        let otherReply = try #require(requests.replies.last)
        _ = requests.images([work, sameURL], shown: [work])
        otherReply(icon)
        #expect(requests.changes == 1)
        #expect(requests.images([work, other, sameURL], shown: [other])[other.id] == nil)
        #expect(requests.urls == [work.url!, other.url!, other.url!])
    }

    @Test func cachesNilUntilTheItemGoesLive() {
        let requests = FaviconRequests()
        let row = faviconRow()
        let duplicate = faviconRow("other")
        let existing = [row, duplicate]
        _ = requests.images(existing)
        requests.replies[0](nil)

        #expect(requests.images(existing).isEmpty)
        #expect(requests.urls.count == 1)
        #expect(requests.images(existing, live: [row.id: nil]).isEmpty)
        #expect(requests.urls.count == 2)
    }

    @Test func savedFaviconChangeRetriesUnloadedMissesAndDiscardsOlderReplies() throws {
        let requests = FaviconRequests()
        let missing = faviconRow("missing", "https://affected.test/missing")
        let pending = faviconRow("pending", "https://AFFECTED.test/pending")
        let known = faviconRow("known", "https://affected.test/known")
        let unrelated = faviconRow("unrelated", "https://other.affected.test/")
        let rows = [missing, pending, known, unrelated]
        let icon = NSImage(size: NSSize(width: 16, height: 16))
        _ = requests.images(rows)
        try #require(requests.replies.count == 4)
        requests.replies[0](nil)
        requests.replies[2](icon)
        requests.replies[3](nil)

        #expect(requests.cache.invalidateMisses(forHosts: ["affected.test"]))
        #expect(requests.images(rows)[known.id] === icon)
        try #require(requests.urls == rows.compactMap(\.url) + [missing.url!, pending.url!])
        requests.replies[1](icon)
        #expect(requests.images(rows)[pending.id] == nil)
        requests.replies[4](icon)
        requests.replies[5](icon)
        #expect(requests.images(rows)[missing.id] === icon)
        #expect(requests.images(rows)[pending.id] === icon)
        #expect(!requests.cache.invalidateMisses(forHosts: ["affected.test"]))
    }

    @Test func liveTabWinsAndLateReplyIsIgnored() {
        let requests = FaviconRequests()
        let row = faviconRow()
        let previous = NSImage(size: NSSize(width: 16, height: 16))
        let current = NSImage(size: NSSize(width: 16, height: 16))
        _ = requests.images([row])
        requests.replies[0](previous)
        #expect(requests.images([row])[row.id] === previous)
        #expect(requests.images([row], live: [row.id: current])[row.id] === current)

        _ = requests.images([row])
        #expect(requests.images([row], live: [row.id: nil]).isEmpty)
        requests.replies[1](previous)
        #expect(requests.changes == 1)
        #expect(requests.images([row], live: [row.id: current])[row.id] === current)
    }

    @Test func archivingRemovesTheCachedURL() {
        let requests = FaviconRequests()
        let row = faviconRow()
        _ = requests.images([row])
        requests.replies[0](NSImage(size: NSSize(width: 16, height: 16)))

        #expect(requests.images([]).isEmpty)
        #expect(requests.images([row]).isEmpty)
        #expect(requests.urls.count == 2)
    }

    @Test func changingURLIgnoresOldReplyAndDropsTheOldEntry() {
        let requests = FaviconRequests()
        let row = faviconRow()
        let changed = faviconRow(row.id, "https://changed.test/")
        _ = requests.images([row])
        _ = requests.images([changed])
        requests.replies[0](NSImage(size: NSSize(width: 16, height: 16)))

        #expect(requests.images([changed]).isEmpty)
        #expect(requests.changes == 0)
        #expect(requests.images([row]).isEmpty)
        #expect(requests.urls == [row.url!, changed.url!, row.url!])
    }

    @Test(arguments: [false, true])
    func requestsUseThePresentedRowsAndProfile(privateWindow: Bool) async {
        _ = NSApplication.shared
        class_addProtocol(FaviconHost.self, objc_getProtocol("ARWindowHostAPI")!)
        let host = FaviconHost()
        let pin = faviconRow("pin", "https://pin.test/")
        let favorite = faviconRow("favorite", "https://favorite.test/")
        let split = Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false,
                        id: "split", title: "", url: nil, depth: 0, kind: .split, unloaded: true, lastSelectedAt: nil)
        let pane = faviconRow("pane", "https://pane.test/", parent: split.id)
        let space = SpaceSnapshot(pinnedCount: 1, todayCount: 1, profileKey: "Work",
                                  pinnedId: "pinned", todayId: "today", favoritesId: "favorites",
                                  archiveAfter: .hours12, profileName: "Work", profile: .named("Work"),
                                  id: "work", title: "Work", icon: nil, look: nil, pinnedCollapsed: false,
                                  favorites: [favorite], pinned: [pin], today: [split, pane])
        let snapshot = WorkspaceSnapshot(archive: [], shownSpaceId: space.id, selectedId: nil, spaces: [space])
        let runtime = Runtime()
        runtime.host = host as? any ARWindowHostAPI
        runtime.isPrivateWindow = privateWindow
        runtime.snapshot = snapshot
        runtime.sidebar = SidebarView(snapshot: snapshot)
        runtime.scheduleSidebarRowPresentation()
        runtime.scheduleSidebarRowPresentation()
        #expect(host.tabReads == 0)
        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            RunLoop.main.perform(inModes: [.common, .modalPanel]) { done.resume() }
        }

        let expected = privateWindow ? [] : [pin, favorite, pane].compactMap(\.url).sorted()
        #expect(host.tabReads == 1)
        #expect(host.urls.sorted() == expected)
        #expect(host.profiles == Array(repeating: "Work", count: expected.count))
    }

    @Test(arguments: [false, true])
    func previousProfileOrHostReplyCannotFillANewRequest(replaceHost: Bool) {
        let requests = FaviconRequests()
        let row = faviconRow()
        _ = requests.images([row])
        if replaceHost { requests.cache.reset() }
        else { requests.cache.useProfile("Work") }
        requests.cache.useProfile("Default")
        _ = requests.images([row])

        let icon = NSImage(size: NSSize(width: 16, height: 16))
        requests.replies[0](icon)
        #expect(requests.images([row]).isEmpty)
        #expect(requests.changes == 0)
        requests.replies[1](icon)
        #expect(requests.images([row])[row.id] === icon)
    }

    @Test func retriesAfterTheProfileBecomesAvailable() {
        let requests = FaviconRequests()
        let row = faviconRow()
        let duplicate = faviconRow("other")
        requests.available = false
        #expect(requests.images([row, duplicate]).isEmpty)
        #expect(requests.urls.count == 1)
        requests.available = true
        #expect(requests.images([row]).isEmpty)

        let icon = NSImage(size: NSSize(width: 16, height: 16))
        requests.replies[0](icon)
        #expect(requests.images([row])[row.id] === icon)
    }
}
