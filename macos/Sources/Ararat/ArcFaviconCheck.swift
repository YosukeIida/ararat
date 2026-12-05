import AppKit
import AraratEngineAPI
import AraratUI
import SQLite3

@MainActor
final class ArcFaviconCheck {
    nonisolated static let mode = "arc-favicons"
    nonisolated static let argument = "--ararat-arc-favicons"
    private enum Phase: String { case seeding, importing, personal, checkingDefault, work, backfill, checkingNamed }
    private static let existingURL = "https://existing.example.test/"

    private let directory: URL
    private let model: OnboardingModel
    private var phase = Phase.seeding
    private var originalIcon: Data?
    private var results: [String: Bool] = [:]
    private var shownSpace = ""
    private var presentedRows: [String] = []
    private var iconRows: [String] = []

    init(runtime: Runtime, host: any ARWindowHostAPI) throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("arc-favicons-\(UUID())")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
        try OnboardingFixtures.showcaseSidebar.replacingOccurrences(of: ".example.com", with: ".example.test")
            .write(to: directory.appendingPathComponent("StorableSidebar.json"), atomically: true, encoding: .utf8)
        try Self.writeDatabase(directory, profile: "Default",
                               pages: ["https://calendar.example.test/", "https://fav.example.test/1", Self.existingURL])
        let seed = directory.appendingPathComponent("Existing")
        try Self.writeDatabase(seed, profile: "Default", pages: [Self.existingURL],
                               iconURL: "https://existing.example.test/original.png",
                               color: NSColor(deviceRed: 0.8, green: 0.2, blue: 0.25, alpha: 1))
        guard let model = runtime.arcImportModel(directory: directory, detector: OnboardingFixtures.FixtureSourceDetector()) else {
            throw CocoaError(.fileWriteUnknown)
        }
        self.directory = directory
        self.model = model
        seedExistingIcon(from: seed, runtime: runtime, host: host)
    }

    var diagnostics: [String: Any] {
        ["favicon_phase": phase.rawValue, "stage": String(describing: model.stage),
         "shown_space": shownSpace, "presented_rows": presentedRows, "favicon_rows": iconRows, "conditions": results]
    }

    func tick(_ runtime: Runtime, host: any ARWindowHostAPI) {
        shownSpace = runtime.snapshot.shownSpaceId ?? ""
        presentedRows = runtime.sidebar?.faviconRows(in: shownSpace).map(\.id).sorted() ?? []
        iconRows = runtime.sidebar?.rowPresentation.favicons.keys.sorted() ?? []
        switch phase {
        case .seeding, .checkingDefault, .checkingNamed:
            break
        case .importing:
            if model.stage == .whatToImport, model.canImport {
                model.setImportChoice(.history, enabled: false)
                model.setImportChoice(.passwords, enabled: false)
                model.advance()
            }
            if model.stage == .defaultBrowser { model.notNow() }
            guard model.stage == .done, runtime.snapshot.spaces.contains(where: { $0.id == "space-personal" }) else { return }
            phase = .personal
            runtime.switchWorkspaceSpace("space-personal", selectRow: false) { _ in }
        case .personal:
            guard runtime.snapshot.shownSpaceId == "space-personal",
                  let sidebar = runtime.sidebar else { return }
            let ids: Set<String> = ["tab-calendar", "tab-fav-1", "tab-fav-2"]
            guard ids.isSubset(of: Set(sidebar.rowPresentation.favicons.keys)) else { return }
            results["exact_pin"] = true
            results["exact_favourite"] = true
            results["same_host_favourite"] = true
            results["default_rows_never_opened"] = Self.unopened(ids, runtime: runtime, host: host)
            phase = .checkingDefault
            let pages = Self.workspaceURLs(profile: "Default", runtime: runtime)
            host.checkFaviconHistoryRows(forPageURLs: pages, profileDirectory: "Default") { [weak self, weak runtime] count in
                guard let self, let runtime else { return }
                self.results["unvisited_default_pages_have_no_history_rows"] = count == 0
                self.phase = .work
                runtime.switchWorkspaceSpace("space-work", selectRow: false) { _ in }
            }
            let accepted = host.favicon(forPageURL: Self.existingURL, profileDirectory: "Default") { [weak self] image in
                guard let self else { return }
                self.results["existing_favicon_preserved"] = image?.tiffRepresentation == self.originalIcon
            }
            if !accepted { results["existing_favicon_preserved"] = false }
        case .work:
            guard runtime.snapshot.shownSpaceId == "space-work", results["existing_favicon_preserved"] != nil else { return }
            phase = .backfill
            let accepted = host.favicon(forPageURL: "https://metrics.example.test/a", profileDirectory: "University") { [weak self, weak runtime] image in
                guard let self, let runtime else { return }
                self.results["named_profile_initial_miss"] = image == nil
                do {
                    try Self.writeDatabase(self.directory, profile: "University", pages: ["https://metrics.example.test/a"])
                    runtime.backfillArcFavicons(directory: self.directory)
                } catch {
                    runtime.finishBrowserCheck(ok: false, values: ["error": String(describing: error)])
                }
            }
            if !accepted { phase = .work }
        case .backfill:
            guard runtime.sidebar?.rowPresentation.favicons["tab-metrics-a"] != nil else { return }
            results["backfilled_named_profile"] = true
            results["named_row_never_opened"] = Self.unopened(["tab-metrics-a"], runtime: runtime, host: host)
            phase = .checkingNamed
            let pages = Self.workspaceURLs(profile: "University", runtime: runtime)
            host.checkFaviconHistoryRows(forPageURLs: pages, profileDirectory: "University") { [weak self, weak runtime] count in
                guard let self, let runtime else { return }
                self.results["unvisited_named_pages_have_no_history_rows"] = count == 0
                runtime.finishBrowserCheck(ok: self.results.values.allSatisfy { $0 }, values: self.diagnostics)
            }
        }
    }

    private func seedExistingIcon(from seed: URL, runtime: Runtime, host: any ARWindowHostAPI) {
        PrivacyCheckEngine.seedVisit(profile: "Default", url: Self.existingURL, daysAgo: 0) { [weak self, weak runtime, weak host] seeded in
            guard let self, let runtime, let host else { return }
            guard seeded else {
                runtime.finishBrowserCheck(ok: false, values: ["error": "Could not seed existing History visit"])
                return
            }
            host.importArcFavicons(from: seed.path, profileDirectory: "Default", pageURLs: [],
                                   backfill: false) { [weak self, weak runtime, weak host] imported in
                guard let self, let runtime, let host else { return }
                guard imported, host.favicon(forPageURL: Self.existingURL, profileDirectory: "Default", completion: { [weak self, weak runtime] image in
                    guard let self, let runtime else { return }
                    guard let data = image?.tiffRepresentation else {
                        runtime.finishBrowserCheck(ok: false, values: ["error": "Seeded favicon was missing"])
                        return
                    }
                    self.originalIcon = data
                    self.phase = .importing
                    self.model.advance()
                    self.model.advance()
                }) else {
                    runtime.finishBrowserCheck(ok: false, values: ["error": "Could not seed existing favicon mapping"])
                    return
                }
            }
        }
    }

    private static func workspaceURLs(profile: String, runtime: Runtime) -> [String] {
        runtime.snapshot.spaces.filter { $0.profileName == profile }
            .flatMap { $0.favorites + $0.pinned + $0.today }.compactMap(\.url)
    }

    private static func unopened(_ ids: Set<String>, runtime: Runtime, host: any ARWindowHostAPI) -> Bool {
        let rows = runtime.snapshot.spaces.flatMap { $0.favorites + $0.pinned + $0.today }
        let unloaded = Set(rows.filter(\.unloaded).map(\.id))
        let live = (host.tabs() as? [any ARTabAPI] ?? []).compactMap(\.itemId)
        return ids.isSubset(of: unloaded) && ids.isDisjoint(with: live)
    }

    static func writeDatabase(_ source: URL, profile: String, pages: [String],
                                      iconURL: String = "https://fixture.example.test/icon.png",
                                      color: NSColor = NSColor(deviceRed: 0.25, green: 0.45, blue: 0.8, alpha: 1)) throws {
        let directory = source.appendingPathComponent("User Data").appendingPathComponent(profile)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let path = directory.appendingPathComponent("Favicons").path
        var db: OpaquePointer?
        defer { if let db { sqlite3_close(db) } }
        guard sqlite3_open_v2(path, &db, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE, nil) == SQLITE_OK else {
            throw CocoaError(.fileWriteUnknown)
        }
        let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 16, pixelsHigh: 16,
                                      bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                      colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        for y in 0..<16 {
            for x in 0..<16 { bitmap.setColor(color, atX: x, y: y) }
        }
        let bytes = bitmap.representation(using: .png, properties: [:])!
        let hex = bytes.map { String(format: "%02x", $0) }.joined()
        let mappings = pages.map { "INSERT INTO icon_mapping VALUES ('\($0)', 1);" }.joined(separator: "\n")
        let sql = """
            CREATE TABLE favicons(id INTEGER PRIMARY KEY, url, icon_type);
            CREATE TABLE icon_mapping(page_url, icon_id);
            CREATE TABLE favicon_bitmaps(id INTEGER PRIMARY KEY, icon_id, width, height, image_data);
            INSERT INTO favicons VALUES (1, '\(iconURL)', 1);
            INSERT INTO favicon_bitmaps VALUES (1, 1, 16, 16, X'\(hex)');
            \(mappings)
            """
        guard sqlite3_exec(db, sql, nil, nil, nil) == SQLITE_OK else { throw CocoaError(.fileWriteUnknown) }
    }
}
