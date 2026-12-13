import AppKit
import AraratEngineAPI
import AraratUI
import SQLite3

@MainActor
enum ArcDataImportCheck {
    nonisolated static let mode = "arc-data"
    nonisolated static let argument = "--ararat-arc-data"
    private static let url = "https://arcdata-migration.invalid/visited"
    private static let spaces: Set<String> = ["space-work", "space-personal", "space-reading"]

    static func run(_ runtime: Runtime, host: any ARWindowHostAPI) async {
        var conditions: [String: Bool] = [:]
        var reports: [[String]] = []
        let earlier = CommandLine.arguments.contains("--ararat-arc-data-existing")
        var errorMessage: String?
        defer {
            var values: [String: Any] = ["conditions": conditions, "reports": reports, "earlier_import": earlier]
            if let errorMessage { values["error"] = errorMessage }
            runtime.finishBrowserCheck(ok: errorMessage == nil && !conditions.values.contains(false), values: values)
        }

        do {
            let profileArgument = "--user-data-dir="
            guard let argument = CommandLine.arguments.first(where: { $0.hasPrefix(profileArgument) }),
                  let passwords = runtime.passwordsHandle(profile: "Default") else {
                throw CheckError(description: "Missing scratch profile or password store")
            }
            let profile = URL(fileURLWithPath: String(argument.dropFirst(profileArgument.count))).resolvingSymlinksInPath()
            let temporary = [NSTemporaryDirectory(), "/private/tmp"].map {
                URL(fileURLWithPath: $0).resolvingSymlinksInPath().path + "/"
            }
            guard temporary.contains(where: { profile.path.hasPrefix($0) }) else {
                throw CheckError(description: "The Arc data check requires a scratch profile")
            }
            let marker = profile.appendingPathComponent("Default/Ararat Arc Favicons Imported")
            let directory = profile.deletingLastPathComponent().appendingPathComponent("arcdata-\(UUID())")
            defer { try? FileManager.default.removeItem(at: directory) }
            try Self.makeFixture(directory, passwords: passwords)

            let all = Set(OnboardingImportChoice.allCases)
            let expectedSpaces = Set(runtime.snapshot.spaces.map(\.id)).union(Self.spaces)
            if earlier {
                let seeded = try await runImport(runtime, directory: directory, expected: all, chosen: [.workspace])
                conditions["workspace_only"] = seeded.summary?.spaces == Self.spaces.count &&
                    !seeded.lines.contains { $0.id.hasPrefix("history-") || $0.id.hasPrefix("passwords-") }
                try await wait("Workspace favicon marker") { FileManager.default.fileExists(atPath: marker.path) }
                let originalHistory = await host.queryHistory("arcdata-migration")
                conditions["history_empty_before_data_import"] = originalHistory.isEmpty
                let originalIcon = await favicon(host)
                conditions["favicon_empty_before_data_import"] = originalIcon == nil
            }

            let expected: Set<OnboardingImportChoice> = earlier ? [.history, .passwords] : all
            let imported = try await runImport(runtime, directory: directory, expected: expected, closeOpener: true)
            reports.append(imported.lines.map(\.text))
            conditions["workspace_summary"] = earlier ? imported.summary == nil : imported.summary?.spaces == Self.spaces.count
            conditions["history_writes"] = imported.lines.contains { $0.text == "Default history: 2 added, 0 existing, 0 skipped by retention." }
            conditions["passwords_written"] = imported.lines.contains { $0.text == "Default passwords: 3 added, 1 existing, 0 conflicts." }
            conditions["opener_closed_browser_data"] = conditions["history_writes"] == true && conditions["passwords_written"] == true
            conditions["unreadable_profiles_reported"] = imported.lines.contains { $0.id == "history-University" && $0.text.contains("could not be read") } &&
                imported.lines.contains { $0.id == "passwords-University" && $0.text.contains("could not be read") }
            if earlier {
                let repeated = try await runImport(runtime, directory: directory, expected: expected)
                reports.append(repeated.lines.map(\.text))
                conditions["history_idempotent"] = repeated.lines.contains { $0.text == "Default history: 0 added, 2 existing, 0 skipped by retention." }
                conditions["passwords_idempotent"] = repeated.lines.contains { $0.text == "Default passwords: 0 added, 4 existing, 0 conflicts." }
                // The check cannot force HistoryBackend's singleton transaction commit after kCommitIntervalSeconds (10 s).
                try await Task.sleep(for: .seconds(12))
                let counts = try copiedHistoryCounts(profile.appendingPathComponent("Default/History"), in: directory)
                conditions["history_sql_visit_count"] = counts.visits == 2
                conditions["history_sql_source_count"] = counts.imported == 2
            }
            try await wait("Workspace spaces") { Set(runtime.snapshot.spaces.map(\.id)) == expectedSpaces }
            conditions["no_duplicate_spaces"] = runtime.snapshot.spaces.count == expectedSpaces.count
            let rows = await host.queryHistory("arcdata-migration")
            conditions["history_query"] = rows.contains { $0["url"] as? String == url }
            conditions["history_favicon"] = await favicon(host) != nil
            var passwordCount = 0
            try await wait("Saved password rows") {
                let (state, rows) = await passwords.snapshot()
                passwordCount = rows.filter { $0.website.contains("arc-fixture-") }.count
                return state == .ready && passwordCount == 3
            }
            conditions["three_saved_passwords"] = passwordCount == 3
        } catch {
            errorMessage = String(describing: error)
        }
    }

    private struct CheckError: Error {
        let description: String
    }

    private static func runImport(_ runtime: Runtime, directory: URL,
                                  expected: Set<OnboardingImportChoice>,
                                  chosen: Set<OnboardingImportChoice>? = nil, closeOpener: Bool = false) async throws -> OnboardingModel {
        var opener: Runtime?
        if closeOpener {
            opener = Runtime()
            opener?.root = runtime
            opener?.workspace = runtime.workspace
        }
        guard let model = (opener ?? runtime).arcImportModel(directory: directory, detector: OnboardingFixtures.FixtureSourceDetector()) else {
            throw CheckError(description: "Could not open Arc import")
        }
        let window = OnboardingWindowController(model: model)
        window.open()
        defer { window.close() }
        try await wait("Import choices") { model.canImport }
        guard model.importChoices == expected else {
            throw CheckError(description: "Unexpected default choices: \(model.importChoices.map(\.rawValue).sorted())")
        }
        for choice in expected.subtracting(chosen ?? expected) {
            guard window.checkClick("onboarding-choice-\(choice.rawValue)") else {
                throw CheckError(description: "Could not change \(choice.rawValue)")
            }
        }
        guard window.checkClick("onboarding-next") else {
            throw CheckError(description: "Could not start import")
        }
        try await wait("Default browser screen") { model.stage == .defaultBrowser }
        guard window.checkClick("onboarding-not-now") else {
            throw CheckError(description: "Could not leave default browser unchanged")
        }
        if closeOpener {
            window.window?.performClose(nil)
            weak var released = opener
            opener = nil
            guard released == nil, window.window?.isVisible == false else {
                throw CheckError(description: "Import did not release the opener or hide progress")
            }
        }
        try await wait("Done screen") { model.stage == .done }
        return model
    }

    private static func wait(_ milestone: String, until ready: () async -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(12)
        while !(await ready()) {
            guard ContinuousClock.now < deadline else { throw CheckError(description: "Timed out: \(milestone)") }
            try await Task.sleep(for: .milliseconds(20))
        }
    }

    private static func favicon(_ host: any ARWindowHostAPI) async -> NSImage? {
        await withCheckedContinuation { continuation in
            if !host.favicon(forPageURL: url, profileDirectory: "Default", completion: { continuation.resume(returning: $0) }) {
                continuation.resume(returning: nil)
            }
        }
    }

    private static func copiedHistoryCounts(_ history: URL, in directory: URL) throws -> (visits: Int, imported: Int) {
        let files = FileManager.default
        let folder = directory.appendingPathComponent("history-check")
        try files.createDirectory(at: folder, withIntermediateDirectories: false)
        let copy = folder.appendingPathComponent("History")
        try files.copyItem(at: history, to: copy)
        for suffix in ["-journal", "-wal", "-shm"] {
            let sidecar = URL(fileURLWithPath: history.path + suffix)
            if files.fileExists(atPath: sidecar.path) {
                try files.copyItem(at: sidecar, to: URL(fileURLWithPath: copy.path + suffix))
            }
        }

        var db: OpaquePointer?
        defer { if let db { sqlite3_close(db) } }
        guard sqlite3_open_v2(copy.path, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else {
            throw CheckError(description: "Could not open copied Ararat History")
        }
        let sql = """
            SELECT count(*), count(CASE WHEN visit_source.source = 1000 THEN 1 END)
            FROM visits JOIN urls ON urls.id = visits.url
            LEFT JOIN visit_source ON visit_source.id = visits.id
            WHERE urls.url = '\(url)'
            """
        var statement: OpaquePointer?
        defer { if let statement { sqlite3_finalize(statement) } }
        guard sqlite3_prepare_v2(db, sql, -1, &statement, nil) == SQLITE_OK,
              sqlite3_step(statement) == SQLITE_ROW else {
            throw CheckError(description: "Could not read visits from copied Ararat History")
        }
        return (Int(sqlite3_column_int(statement, 0)), Int(sqlite3_column_int(statement, 1)))
    }

    private static func makeFixture(_ directory: URL, passwords: any ARPasswordsAPI) throws {
        try ArcFaviconCheck.writeDatabase(directory, profile: "Default", pages: [url])
        try OnboardingFixtures.showcaseSidebar.write(to: directory.appendingPathComponent("StorableSidebar.json"),
                                                      atomically: true, encoding: .utf8)
        let profile = directory.appendingPathComponent("User Data/Default")
        guard passwords.checkWriteArcFixture(profile.appendingPathComponent("Login Data").path) else {
            throw CheckError(description: "Could not write fixture Login Data")
        }
        try writeHistoryFixture(profile)
    }

    static func writeHistoryFixture(_ profile: URL) throws {
        let path = profile.appendingPathComponent("History").path
        var db: OpaquePointer?
        defer { if let db { sqlite3_close(db) } }
        guard sqlite3_open_v2(path, &db, SQLITE_OPEN_CREATE | SQLITE_OPEN_READWRITE, nil) == SQLITE_OK else {
            throw CheckError(description: "Could not create fixture History")
        }
        let micros = Int64((Date().timeIntervalSince1970 + 11_644_473_600) * 1_000_000)
        let sql = """
            CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, hidden INTEGER, typed_count INTEGER);
            CREATE TABLE visits(id INTEGER PRIMARY KEY, url INTEGER, visit_time INTEGER, transition INTEGER);
            INSERT INTO urls VALUES (1, '\(url)', 'Arcdata migration fixture', 0, 2);
            INSERT INTO visits VALUES (1, 1, \(micros - 86_400_000_000), 0x20000001), (2, 1, \(micros), 0x20000001);
            """
        guard sqlite3_exec(db, sql, nil, nil, nil) == SQLITE_OK else {
            throw CheckError(description: "Could not write fixture History")
        }
    }
}
