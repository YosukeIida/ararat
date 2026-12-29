import CryptoKit
import Darwin
import Foundation
import Security

struct SyncAccounts {
    let base: String
    var current: String { base + "-v12" }
    var legacy: [String] { [base, base + "-v9", base + "-v11"] }

    init(path: String) {
        let url = URL(fileURLWithPath: path).standardizedFileURL.resolvingSymlinksInPath()
        base = SHA256.hash(data: Data(url.path.utf8)).map { String(format: "%02x", $0) }.joined()
    }
}

struct LegacySyncSlot {
    let credentials: any SyncCredentialSlot
    let pins: any SyncPinsSlot
}

final class SyncPlatformAdapter: SyncPlatform, @unchecked Sendable {
    private let accounts: SyncAccounts
    private let account: String
    private let path: String
    private let backupDirectory: URL
    private let lock = NSLock()
    private let boot: String?

    private let userData: URL?

    func allocateProfiles(count: UInt64, registered: [String], existing: [String]) throws -> [String] {
        guard let userData else { throw CoreError.Store(message: "The profile directory is unavailable.") }
        return try SyncProfileDirectory.allocate(count, in: userData, registered: registered, existing: existing)
    }

    init(path: String, userData: URL? = nil, account: String? = nil) {
        self.path = path
        accounts = SyncAccounts(path: path)
        self.account = account ?? accounts.current
        self.userData = userData
        backupDirectory = URL(fileURLWithPath: path).deletingLastPathComponent().appendingPathComponent("Sync Backups")
        var length = 128
        var buffer = [UInt8](repeating: 0, count: length)
        boot = sysctlbyname("kern.bootsessionuuid", &buffer, &length, nil, 0) == 0
            ? String(decoding: buffer.prefix(while: { $0 != 0 }), as: UTF8.self)
            : nil
    }

    private var legacySlots: [LegacySyncSlot] {
        accounts.legacy.map {
            LegacySyncSlot(credentials: KeychainSyncCredentials(legacyAccount: $0),
                           pins: SyncPlatformAdapter(path: path, account: $0))
        }
    }

    func resetKeys(current: any SyncCredentialSlot) -> SyncResetKeys {
        SyncResetKeys(account: account, current: current, pins: self, legacy: legacySlots)
    }

    private var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "net.iodine2.ararat.sync-pins",
            kSecAttrAccount as String: account,
            kSecAttrSynchronizable as String: false,
            kSecUseDataProtectionKeychain as String: true,
        ]
    }

    private func readSlot() throws -> Data? {
        var lookup = query
        lookup[kSecReturnData as String] = true
        lookup[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(lookup as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let value = result as? Data else {
            throw CoreError.Store(message: "Could not read independent sync pins (\(status)).")
        }
        return value
    }

    func removeLegacySync(backup: String?) -> Bool {
        Self.removeLegacySync(legacySlots, directory: backupDirectory, backup: backup)
    }

    static func removeLegacySync(_ slots: [LegacySyncSlot], directory: URL, backup: String?) -> Bool {
        do {
            for slot in slots {
                try slot.pins.removePins()
                try cleanLegacyPublication(directory: directory, backup: backup, credentials: slot.credentials) { path in
                    try removeLegacyFile(in: directory, path: path)
                }
            }
            return true
        } catch {
            return false
        }
    }

    static func removeLegacyFile(in directory: URL, path: String) throws {
        let fd = open(directory.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW)
        if fd < 0 && errno == ENOENT { return }
        guard fd >= 0 else { throw CocoaError(.fileReadUnknown) }
        defer { close(fd) }
        if unlinkat(fd, URL(fileURLWithPath: path).lastPathComponent, 0) != 0 && errno != ENOENT {
            throw CocoaError(.fileWriteUnknown)
        }
    }

    static func cleanLegacyPublication(directory: URL, backup: String?, credentials: any SyncCredentialSlot,
                                       removeFile: (String) throws -> Void) throws {
        if let backup,
           let id = UUID(uuidString: URL(fileURLWithPath: backup).deletingPathExtension().lastPathComponent),
           directory.appendingPathComponent(id.uuidString + ".sqlite").path == backup,
           let data = try credentials.read(),
           let saved = try? JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: data),
           saved.backup == backup {
            try removeFile(backup + ".review")
            try removeFile(backup)
        }
        for item in SyncCredentialItem.allCases { try credentials.remove(item) }
    }

    func pinRead() throws -> Data? {
        try lock.withLock { try readSlot() }
    }

    func pinAdvance(expected: Data?, next: Data) throws {
        try lock.withLock {
            guard try readSlot() == expected else {
                throw CoreError.Store(message: "Independent sync pins changed.")
            }
            let status: OSStatus
            if expected == nil {
                var entry = query
                entry[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
                entry[kSecValueData as String] = next
                status = SecItemAdd(entry as CFDictionary, nil)
            } else {
                status = SecItemUpdate(query as CFDictionary, [kSecValueData as String: next] as CFDictionary)
            }
            guard status == errSecSuccess else {
                throw CoreError.Store(message: "Could not update independent sync pins (\(status)).")
            }
        }
    }

    func removePins() throws {
        try lock.withLock {
            let status = SecItemDelete(query as CFDictionary)
            guard status == errSecSuccess || status == errSecItemNotFound else {
                throw CoreError.Store(message: "Could not remove independent sync pins (\(status)).")
            }
        }
    }

    private static let samples = SyncRelayClock()
    func relayClock() -> SyncRelayClock { Self.samples }
    func clock() -> SyncClockReading? {
        guard let boot, !boot.isEmpty else { return nil }
        var info = mach_timebase_info_data_t()
        guard mach_timebase_info(&info) == KERN_SUCCESS, info.denom != 0 else { return nil }
        let millis = Double(mach_continuous_time()) * Double(info.numer) / Double(info.denom) / 1_000_000
        return SyncClockReading(boot: boot, monotonicMillis: UInt64(millis))
    }

    func request(request: SyncHttpRequest) throws -> SyncHttpResponse {
        guard let url = URL(string: request.url),
              url.scheme == "https" || (url.scheme == "http" && url.host == "127.0.0.1"),
              let limit = Int(exactly: request.responseLimit) else {
            throw CoreError.Store(message: "Invalid relay request.")
        }
        var outbound = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 15)
        outbound.httpMethod = request.method
        outbound.allHTTPHeaderFields = request.headers
        outbound.httpBody = request.body.isEmpty ? nil : request.body
        let transfer = Transfer(limit: limit)
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil
        config.urlCache = nil
        config.urlCredentialStorage = nil
        let session = URLSession(configuration: config, delegate: transfer, delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        session.dataTask(with: outbound).resume()
        return try transfer.finish()
    }

    static func retryDelay(_ header: String?) -> UInt64? {
        guard let header, header.utf8.allSatisfy({ (48...57).contains($0) }),
              let delay = UInt64(header), delay <= 86400 else { return nil }
        return delay
    }

    private final class Transfer: NSObject, URLSessionDataDelegate, @unchecked Sendable {
        private let limit: Int
        private let done = DispatchSemaphore(value: 0)
        private var status: UInt16?
        private var retryAfter: UInt64?
        private var body = Data()
        private var failure: Error?

        init(limit: Int) { self.limit = limit }

        func urlSession(_ session: URLSession, task: URLSessionTask,
                        willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                        completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
            completionHandler(nil)
        }

        func urlSession(_ session: URLSession, dataTask: URLSessionDataTask,
                        didReceive response: URLResponse,
                        completionHandler: @escaping @Sendable (URLSession.ResponseDisposition) -> Void) {
            retryAfter = SyncPlatformAdapter.retryDelay((response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Retry-After"))
            status = (response as? HTTPURLResponse).flatMap { UInt16(exactly: $0.statusCode) }
            completionHandler(status != nil && response.expectedContentLength <= Int64(limit) ? .allow : .cancel)
        }

        func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
            guard data.count <= limit - body.count else { dataTask.cancel(); return }
            body.append(data)
        }

        func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
            failure = error
            done.signal()
        }

        func finish() throws -> SyncHttpResponse {
            guard done.wait(timeout: .now() + 20) == .success,
                  let status, failure == nil || status == 429 else {
                throw CoreError.Store(message: "Could not read a bounded relay response.")
            }
            return SyncHttpResponse(retryAfter: retryAfter, status: status, body: failure == nil ? body : Data())
        }
    }
}

struct SyncResetKeys {
    let account: String
    let current: any SyncCredentialSlot
    let pins: any SyncPinsSlot
    let legacy: [LegacySyncSlot]

    private struct Manifest: Codable {
        let account: String
        let hashes: [Data?]
        let candidates: [Data?]?
        let admissions: [Data?]?
    }

    private typealias Entry = (read: () throws -> Data?, remove: () throws -> Void)

    private var entries: [Entry] {
        func credentials(_ slot: any SyncCredentialSlot) -> [Entry] {
            SyncCredentialItem.enrollment.reversed().map { item in
                ({ try slot.read(item) }, { try slot.remove(item) })
            }
        }
        let old: [Entry] = legacy.flatMap { slot in
            [(slot.pins.pinRead, slot.pins.removePins)] + credentials(slot.credentials)
        }
        return old
            + [(pins.pinRead, pins.removePins)] + credentials(current)
    }

    private var candidates: [Entry] {
        (legacy.map(\.credentials) + [current]).map { slot in
            ({ try slot.read(.recoveryCandidate) }, { try slot.remove(.recoveryCandidate) })
        }
    }

    private var admissions: [Entry] {
        (legacy.map(\.credentials) + [current]).flatMap { slot in
            [SyncCredentialItem.replicaRecovery, .rejoin].map { item in
                ({ try slot.read(item) }, { try slot.remove(item) })
            }
        }
    }

    private func fingerprint(_ entry: Entry) throws -> Data? {
        try entry.read().map { Data(SHA256.hash(data: $0)) }
    }

    func manifest() throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = .sortedKeys
        return try encoder.encode(Manifest(account: account, hashes: entries.map(fingerprint), candidates: candidates.map(fingerprint), admissions: admissions.map(fingerprint)))
    }

    func remove(_ manifest: Data) throws {
        let expected = try JSONDecoder().decode(Manifest.self, from: manifest)
        let keys = entries + candidates + admissions
        let hashes = expected.hashes + (expected.candidates ?? Array(repeating: nil, count: candidates.count))
            + (expected.admissions ?? Array(repeating: nil, count: admissions.count))
        let changed = CoreError.Store(message: "The sync keys on this Mac changed.")
        guard expected.account == account, expected.hashes.count == entries.count, hashes.count == keys.count else { throw changed }
        func matches(_ index: Int) throws -> Bool {
            guard let found = try fingerprint(keys[index]) else { return true }
            return found == hashes[index]
        }
        guard try keys.indices.allSatisfy(matches) else { return }
        for index in keys.indices {
            guard try matches(index) else { return }
            try keys[index].remove()
        }
        for key in keys where try key.read() != nil { throw changed }
    }
}

struct RecoveryRecord: Codable {
    var limit: SyncRotationLimit?
    let previous: Data?
    let plan: Data
}

func decodeSyncRecord<T: Decodable>(_ type: T.Type, from data: Data) throws -> T {
    do { return try JSONDecoder().decode(type, from: data) }
    catch { throw CoreError.Store(message: unreadableSyncMessage()) }
}

extension SyncCredentialSlot {
    func saveRecoveryLimit(_ limit: SyncRotationLimit?) throws {
        guard var record = try recoveryRecord() else { throw CoreError.Store(message: "Recovery changed.") }
        record.limit = limit
        try save(JSONEncoder().encode(record), as: .replicaRecovery)
    }

    func recoveryRecord() throws -> RecoveryRecord? {
        try read(.replicaRecovery).map { try decodeSyncRecord(RecoveryRecord.self, from: $0) }
    }

    func recoveryRead() throws -> Data? { try recoveryRecord()?.plan }

    func recoverySave(expected: Data?, next: Data) throws {
        let old = try recoveryRecord()
        let previous = try read()
        guard old?.plan == expected, old == nil || old?.previous == previous,
              try read(.pairing) == nil, try read(.rejoin) == nil else {
            throw CoreError.Store(message: "Sync credentials changed.")
        }
        try save(JSONEncoder().encode(RecoveryRecord(previous: previous, plan: next)), as: .replicaRecovery)
    }

    func installAdmission(_ saved: WorkspaceSync.SavedGroup) throws {
        try save(JSONEncoder().encode(saved))
        for item in [SyncCredentialItem.rotation, .replacement, .recoveryCandidate] { try remove(item) }
    }

    func recoveryInstall(expected: Data, credentials: Data, backup: String) throws {
        guard let record = try recoveryRecord(), record.plan == expected else {
            throw CoreError.Store(message: "Recovery changed.")
        }
        let data = try read()
        if data != record.previous {
            guard let data, let old = try? JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: data),
                  old.replica == true, !old.creator, old.credentials == credentials, old.backup == backup else {
                throw CoreError.Store(message: "Sync credentials changed.")
            }
        }
        try installAdmission(WorkspaceSync.SavedGroup(credentials: credentials, backup: backup, creator: false, replica: true))
    }

    func recoveryClear(expected: Data) throws {
        guard try recoveryRead() == expected else { throw CoreError.Store(message: "Recovery changed.") }
        try remove(.replicaRecovery)
    }
}

extension SyncPlatformAdapter {
    func recoveryRead() throws -> Data? {
        try lock.withLock { try KeychainSyncCredentials(path: path).recoveryRead() }
    }

    func recoverySave(expected: Data?, next: Data) throws {
        try lock.withLock { try KeychainSyncCredentials(path: path).recoverySave(expected: expected, next: next) }
    }

    func recoveryInstall(expected: Data, credentials: Data, backup: String) throws {
        try lock.withLock {
            try KeychainSyncCredentials(path: path).recoveryInstall(expected: expected, credentials: credentials, backup: backup)
        }
    }

    func recoveryClear(expected: Data) throws {
        try lock.withLock { try KeychainSyncCredentials(path: path).recoveryClear(expected: expected) }
    }
}
