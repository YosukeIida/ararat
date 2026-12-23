import Darwin
import Foundation
import SQLite3

public protocol SyncPinsSlot: SyncPlatform {
    func removePins() throws
}

extension SyncPlatformAdapter: SyncPinsSlot {}

public struct SyncPinsCheck {
    public static let mode = "syncpins"
    public static let argument = "--ararat-check=" + mode
    public static let crashArgument = "--ararat-syncpins-crash="
    static let syncTables = ["sync_anchor", "sync_frontier", "sync_log_context", "sync_log_validation", "sync_fence", "sync_time", "sync_clear",
                             "sync_download", "sync_retired_checkpoint", "sync_checkpoint_release",
                             "sync_checkpoint_retry", "sync_checkpoint_upload", "sync_checkpoint_progress",
                             "sync_clear_cursor", "sync_visit_boundary", "sync_selected", "sync_previous_local", "sync_pair_anchor",
                             "sync_initial_publish", "sync_initial_edit", "sync_local_key"]

    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ description: String) { self.description = description }
    }

    let root: URL
    let platform: (String) -> SyncPinsSlot
    let crash: (String) throws -> Bool

    init(root: URL, platform: @escaping (String) -> SyncPinsSlot, crash: @escaping (String) throws -> Bool) {
        self.root = root
        self.platform = platform
        self.crash = crash
    }

    public static func isRequested(_ arguments: [String]) -> Bool {
        arguments.contains(argument) || arguments.contains { $0.hasPrefix(crashArgument) }
    }

    public static func main(arguments: [String], executable: String) -> Int32 {
        if let path = arguments.first(where: { $0.hasPrefix(crashArgument) }).map({ String($0.dropFirst(crashArgument.count)) }) {
            guard arguments.count == 2, scratchRoot(forDatabase: path, named: "crash") != nil else { return 2 }
            return crashAfterAdvance(path: path)
        }
        var result: [String: Any]
        do {
            let root = try scratch(arguments: arguments)
            let check = SyncPinsCheck(root: root, platform: { SyncPlatformAdapter(path: $0) }) { path in
                try spawnCrashChild(executable: executable, path: path) == SIGKILL
            }
            result = check.run()
            try? FileManager.default.removeItem(at: root)
        } catch {
            result = ["ok": false, "error": "\(error)", "conditions": [String: Bool](), "failed_conditions": ["scratch_guard"]]
        }
        result["check"] = mode
        if let data = try? JSONSerialization.data(withJSONObject: result, options: [.sortedKeys]) {
            FileHandle.standardOutput.write(data)
            FileHandle.standardOutput.write(Data([10]))
        }
        return result["ok"] as? Bool == true ? 0 : 1
    }

    static func scratch(arguments: [String], temporaryRoots: [String] = [NSTemporaryDirectory(), "/tmp"]) throws -> URL {
        let args = Array(arguments.dropFirst())
        func value(_ prefix: String) -> String? {
            let matches = args.filter { $0.hasPrefix(prefix) }
            return matches.count == 1 ? String(matches[0].dropFirst(prefix.count)) : nil
        }
        guard let profile = value("--user-data-dir="), let db = value("--ararat-db="), profile.hasPrefix("/"), db.hasPrefix("/"),
              args.count == 5, Set(args) == [argument, "--user-data-dir=" + profile, "--ararat-db=" + db,
                                             "--use-mock-keychain", "--disable-features=SystemNotifications"]
        else { throw Failure("invalid check arguments") }
        let folder = URL(fileURLWithPath: db).deletingLastPathComponent().resolvingSymlinksInPath()
        let parents = temporaryRoots.map { URL(fileURLWithPath: $0).resolvingSymlinksInPath().path }
        guard parents.contains(folder.deletingLastPathComponent().path),
              URL(fileURLWithPath: profile).deletingLastPathComponent().resolvingSymlinksInPath() == folder
        else { throw Failure("use profile and database in one temporary directory") }
        let root = folder.appendingPathComponent("syncpins-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        return root
    }

    static func scratchRoot(forDatabase path: String, named name: String,
                            temporaryRoots: [String] = [NSTemporaryDirectory(), "/tmp"]) -> URL? {
        let url = URL(fileURLWithPath: path)
        let folder = url.deletingLastPathComponent()
        let root = folder.deletingLastPathComponent()
        let parents = temporaryRoots.map { URL(fileURLWithPath: $0).resolvingSymlinksInPath().path + "/" }
        guard path.hasPrefix("/"), url.lastPathComponent == "db.sqlite", folder.lastPathComponent == name,
              root.lastPathComponent.hasPrefix("syncpins-"),
              parents.contains(where: { root.resolvingSymlinksInPath().path.hasPrefix($0) }) else { return nil }
        return root
    }

    static func spawnCrashChild(executable: String, path: String) throws -> Int32? {
        var actions: posix_spawn_file_actions_t?
        posix_spawn_file_actions_init(&actions)
        defer { posix_spawn_file_actions_destroy(&actions) }
        posix_spawn_file_actions_addopen(&actions, STDOUT_FILENO, "/dev/null", O_WRONLY, 0)
        let strings = [executable, crashArgument + path].map { strdup($0) }
        defer { strings.forEach { free($0) } }
        var argv = strings + [nil]
        var pid: pid_t = 0
        let spawned = posix_spawn(&pid, executable, &actions, nil, &argv, environ)
        guard spawned == 0 else { throw Failure("cannot spawn the crash child (\(spawned))") }
        var status: Int32 = 0
        for _ in 0..<1200 {
            let reaped = waitpid(pid, &status, WNOHANG)
            if reaped == pid { return status & 0x7f == 0 ? nil : status & 0x7f }
            if reaped < 0 && errno != EINTR { throw Failure("cannot wait for the crash child (\(errno))") }
            usleep(50_000)
        }
        kill(pid, SIGKILL)
        _ = waitpid(pid, &status, 0)
        throw Failure("crash child timed out")
    }

    static func crashAfterAdvance(path: String) -> Int32 {
        do {
            let store = try WorkspaceStore.openPinnedBrowser(
                path: path, enableInitialShortcut: false, platform: KillAfterAdvance(SyncPlatformAdapter(path: path)))
            _ = try store.createSpaceInProfile(windowId: "w", name: "Crash", spaceId: "crash", directory: "Default")
            try store.saveReplicaPending()
            return 3
        } catch {
            FileHandle.standardError.write(Data("syncpins crash child: \(error)\n".utf8))
            return 4
        }
    }

    final class KillAfterAdvance: SyncPlatform, @unchecked Sendable {
        func recoveryRead() throws -> Data? { try inner.recoveryRead() }
        func recoverySave(expected: Data?, next: Data) throws { try inner.recoverySave(expected: expected, next: next) }
        func recoveryInstall(expected: Data, credentials: Data, backup: String) throws { try inner.recoveryInstall(expected: expected, credentials: credentials, backup: backup) }
        func recoveryClear(expected: Data) throws { try inner.recoveryClear(expected: expected) }
        let inner: SyncPlatform
        init(_ inner: SyncPlatform) { self.inner = inner }
        func allocateProfiles(count: UInt64, registered: [String], existing: [String]) throws -> [String] {
            try inner.allocateProfiles(count: count, registered: registered, existing: existing)
        }
        func removeLegacySync(backup: String?) -> Bool { true }
        func pinRead() throws -> Data? { try inner.pinRead() }
        func pinAdvance(expected: Data?, next: Data) throws {
            try inner.pinAdvance(expected: expected, next: next)
            kill(getpid(), SIGKILL)
        }
        func relayClock() -> SyncRelayClock { inner.relayClock() }
        func clock() -> SyncClockReading? { inner.clock() }
        func request(request: SyncHttpRequest) throws -> SyncHttpResponse { try inner.request(request: request) }
    }

    func run() -> [String: Any] {
        var conditions: [String: Bool] = [:]
        var errors: [String: String] = [:]
        var details: [String: Any] = [:]
        var paths: [String] = []
        func database(_ name: String) throws -> String {
            let folder = root.appendingPathComponent(name)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
            let path = folder.appendingPathComponent("db.sqlite").path
            paths.append(path)
            return path
        }
        func condition(_ name: String, _ body: () throws -> Bool) {
            do { conditions[name] = try body() } catch { conditions[name] = false; errors[name] = "\(error)" }
        }

        condition("keychain_available") {
            let slot = platform(try database("probe"))
            guard try slot.pinRead() == nil else { return false }
            try slot.pinAdvance(expected: nil, next: Data("probe".utf8))
            let stored = try slot.pinRead()
            try slot.removePins()
            return try stored == Data("probe".utf8) && slot.pinRead() == nil
        }

        condition("crash_between_pin_and_commit") {
            let path = try database("crash")
            let slot = platform(path)
            try fixture(path, slot)
            let before = try slot.pinRead()
            let killed = try crash(path)
            let after = try slot.pinRead()
            let mirrored = try Self.query(path, "SELECT anchor FROM sync_replica WHERE slot=0")
            let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
            let pending = try store.verifyReplicaFixture()
            let resumed = try Self.query(path, "SELECT anchor FROM sync_replica WHERE slot=0")
            details["crash"] = ["killed_by_sigkill": killed, "resumed": resumed == after]
            return killed && before != nil && after != nil && before != after && mirrored == before
                && resumed == after && pending > 0 && store.snapshot(windowId: "w").spaces.contains { $0.id == "crash" }
        }

        condition("restore_older_backup_fenced") {
            let path = try database("restore")
            let slot = platform(path)
            let backup = root.appendingPathComponent("restore-backup.sqlite").path
            do {
                let store = try WorkspaceStore.openReplicaFixture(path: path, platform: slot)
                let older = try slot.pinRead()
                try Self.execute(path, "VACUUM INTO '\(backup)'")
                guard older != nil else { return false }
                _ = try store.createSpaceInProfile(windowId: "w", name: "Newer", spaceId: "newer", directory: "Default")
                try store.saveReplicaPending()
            }
            let newer = try slot.pinRead()
            for suffix in ["", "-wal", "-shm"] { try? FileManager.default.removeItem(atPath: path + suffix) }
            try FileManager.default.copyItem(atPath: backup, toPath: path)
            let mirrored = try Self.query(backup, "SELECT anchor FROM sync_replica WHERE slot=0")
            let reopened = try verifyFenced(path, slot, lost: "newer", pins: newer)
            details["restore"] = ["older_backup": mirrored != newer]
            return newer != nil && mirrored != nil && mirrored != newer && reopened
        }

        condition("migration_from_schema5") {
            let path = try database("migration")
            let slot = platform(path)
            do {
                let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
                _ = try store.createSpaceInProfile(windowId: "w", name: "Kept", spaceId: "kept", directory: "Default")
            }
            let currentVersion = try Self.downgradeToSchema5(path)
            let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
            let migrated = try Self.userVersion(path) == currentVersion && Self.syncTablesPresent(path)
            let kept = store.snapshot(windowId: "w").spaces.contains { $0.id == "kept" }
            let disabled = !store.replicaActive()
            _ = try store.createSpaceInProfile(windowId: "w", name: "After", spaceId: "after", directory: "Default")
            return try migrated && kept && disabled && slot.pinRead() == nil
        }

        condition("migration_synced_schema5_reset") {
            let path = try database("migration-synced")
            let slot = platform(path)
            do {
                let member = try WorkspaceStore.openReplicaFixture(path: path, platform: slot)
                _ = try member.createSpaceInProfile(windowId: "w", name: "Local", spaceId: "local", directory: "Default")
            }
            let currentVersion = try Self.downgradeToSchema5(path)
            try slot.removePins()
            let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
            return try !store.replicaActive() && slot.pinRead() == nil
                && store.snapshot(windowId: "w").spaces.contains { $0.id == "local" }
                && Self.userVersion(path) == currentVersion && Self.syncTablesPresent(path)
        }

        condition("rollback_older_keychain_fenced") {
            let path = try database("rollback-older")
            let slot = platform(path)
            try fixture(path, slot)
            let older = try slot.pinRead()
            do {
                let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
                _ = try store.createSpaceInProfile(windowId: "w", name: "Committed", spaceId: "committed", directory: "Default")
                try store.saveReplicaPending()
            }
            let newer = try slot.pinRead()
            guard let older, let newer, older != newer else { return false }
            try slot.pinAdvance(expected: newer, next: older)
            return try verifyFenced(path, slot, lost: nil, pins: older)
        }

        condition("rollback_missing_keychain_fenced") {
            let path = try database("rollback-missing")
            let slot = platform(path)
            try fixture(path, slot)
            try slot.removePins()
            return try verifyFenced(path, slot, lost: nil, pins: nil)
        }

        var leftovers: [String] = []
        for path in paths {
            let slot = platform(path)
            do {
                try slot.removePins()
                if try slot.pinRead() != nil { leftovers.append(path) }
            } catch {
                leftovers.append(path)
                errors["keychain_items_removed"] = "\(error)"
            }
        }
        conditions["keychain_items_removed"] = leftovers.isEmpty && !paths.isEmpty
        let failed = conditions.filter { !$0.value }.map(\.key).sorted()
        return ["ok": failed.isEmpty, "conditions": conditions, "failed_conditions": failed,
                "errors": errors, "details": details, "keychain_leftovers": leftovers]
    }

    func fixture(_ path: String, _ slot: SyncPinsSlot) throws {
        _ = try WorkspaceStore.openReplicaFixture(path: path, platform: slot)
        guard try slot.pinRead() != nil else { throw Failure("fixture did not pin the replica") }
    }

    func verifyFenced(_ path: String, _ slot: SyncPinsSlot, lost: String?, pins: Data?) throws -> Bool {
        do {
            let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
            let spaces = store.snapshot(windowId: "w").spaces.map(\.id)
            guard (try? store.verifyReplicaFixture()) == nil, lost.map({ !spaces.contains($0) }) ?? true else { return false }
            _ = try store.createSpaceInProfile(windowId: "w", name: "Local", spaceId: "local", directory: "Default")
            guard try slot.pinRead() == pins else { return false }
        }
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
        return try (try? store.verifyReplicaFixture()) == nil
            && store.snapshot(windowId: "w").spaces.contains { $0.id == "local" }
            && slot.pinRead() == pins
    }

    static func downgradeToSchema5(_ path: String) throws -> Int {
        guard let currentVersion = try userVersion(path), currentVersion > 5 else {
            throw Failure("expected a current database schema before downgrade")
        }
        let tables = syncTables + ["sync_replica", "sync_rows", "sync_pages", "sync_pace"]
        try execute(path, (tables.map { "DROP TABLE IF EXISTS \($0);" } + ["PRAGMA user_version = 5;"]).joined())
        guard try userVersion(path) == 5, try !syncTablesPresent(path) else { throw Failure("downgrade to schema 5 failed") }
        return currentVersion
    }

    static func userVersion(_ path: String) throws -> Int? {
        try query(path, "PRAGMA user_version").flatMap { Int(String(decoding: $0, as: UTF8.self)) }
    }

    static func syncTablesPresent(_ path: String) throws -> Bool {
        let names = syncTables.map { "'\($0)'" }.joined(separator: ",")
        return try query(path, "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN (\(names))")
            .map { String(decoding: $0, as: UTF8.self) } == String(syncTables.count)
    }

    static func execute(_ path: String, _ sql: String) throws {
        try withDatabase(path) { db in
            guard sqlite3_exec(db, sql, nil, nil, nil) == SQLITE_OK else { throw Failure(String(cString: sqlite3_errmsg(db))) }
        }
    }

    static func query(_ path: String, _ sql: String) throws -> Data? {
        try withDatabase(path) { db in
            var statement: OpaquePointer?
            guard sqlite3_prepare_v2(db, sql, -1, &statement, nil) == SQLITE_OK else { throw Failure(String(cString: sqlite3_errmsg(db))) }
            defer { sqlite3_finalize(statement) }
            switch sqlite3_step(statement) {
            case SQLITE_DONE: return nil
            case SQLITE_ROW:
                let count = Int(sqlite3_column_bytes(statement, 0))
                guard let bytes = sqlite3_column_blob(statement, 0) else { return count == 0 ? Data() : nil }
                return Data(bytes: bytes, count: count)
            default: throw Failure(String(cString: sqlite3_errmsg(db)))
            }
        }
    }

    static func withDatabase<T>(_ path: String, _ body: (OpaquePointer?) throws -> T) throws -> T {
        var db: OpaquePointer?
        defer { sqlite3_close(db) }
        guard sqlite3_open_v2(path, &db, SQLITE_OPEN_READWRITE, nil) == SQLITE_OK else { throw Failure("cannot open \(path)") }
        return try body(db)
    }
}
