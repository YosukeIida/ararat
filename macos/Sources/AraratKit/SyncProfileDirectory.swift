import Foundation

package enum SyncProfileDirectory {
    package static func newName() -> String { "Sync-" + UUID().uuidString }

    private static let historyMarks = ["Ararat Tab History": S_IFDIR, "Ararat Tab History Generation": S_IFREG]

    private static func fileType(_ url: URL) -> mode_t? {
        var info = stat()
        return lstat(url.path, &info) == 0 ? info.st_mode & S_IFMT : nil
    }

    package static func needsRegistration(_ name: String, in root: URL, registered: [String]) throws -> Bool {
        let failure = CoreError.Store(message: "The profile directory could not be verified.")
        guard let id = UUID(uuidString: String(name.dropFirst(5))) else { return false }
        guard name == "Sync-" + id.uuidString else { throw failure }
        let matches = registered.filter { $0.caseInsensitiveCompare(name) == .orderedSame }
        if matches == [name] { return false }
        guard matches.isEmpty, fileType(root) == S_IFDIR else { throw failure }
        let entries = try FileManager.default.contentsOfDirectory(atPath: root.path)
            .filter { $0.caseInsensitiveCompare(name) == .orderedSame }
        if entries.isEmpty { return true }
        let directory = root.appendingPathComponent(name, isDirectory: true)
        guard entries == [name], fileType(directory) == S_IFDIR else { throw failure }
        for entry in try FileManager.default.contentsOfDirectory(atPath: directory.path) {
            guard let expected = historyMarks[entry], fileType(directory.appendingPathComponent(entry)) == expected else {
                throw CoreError.Store(message: "Files remain in a directory Chromium does not recognize.")
            }
        }
        return true
    }

    private static func unused(_ name: String, in root: URL, registered: [String]) throws -> URL {
        guard name.hasPrefix("Sync-"), UUID(uuidString: String(name.dropFirst(5))) != nil,
              !registered.contains(where: { $0.caseInsensitiveCompare(name) == .orderedSame }) else {
            throw CoreError.Store(message: "This profile is already in use. Choose a new profile and try again.")
        }
        return root.appendingPathComponent(name, isDirectory: true)
    }

    package static func reserve(_ name: String, in root: URL) throws {
        let directory = try unused(name, in: root, registered: [])
        var info = stat()
        guard lstat(directory.path, &info) != 0, errno == ENOENT else {
            throw CoreError.Store(message: "Choose Change, then Create a New Profile to use a different folder.")
        }
    }

    package static func create(_ name: String, in root: URL, registered: [String]) throws {
        guard try makeDirectory(name, in: root, registered: registered) else {
            throw CoreError.Store(message: "This profile directory already exists. Choose a new profile and try again.")
        }
        try verify(name, in: root, registered: registered)
    }

    package static func resume(_ name: String, in root: URL, registered: [String]) throws {
        _ = try makeDirectory(name, in: root, registered: registered)
        try verify(name, in: root, registered: registered)
    }

    private static func makeDirectory(_ name: String, in root: URL, registered: [String]) throws -> Bool {
        let directory = try unused(name, in: root, registered: registered)
        if mkdir(directory.path, 0o700) == 0 { return true }
        let code = errno
        if code == EEXIST { return false }
        throw CoreError.Store(message: "Could not create an empty profile. \(String(cString: strerror(code))).")
    }

    package static func allocate(_ count: UInt64, in root: URL, registered: [String],
                                 existing: [String] = [], next: () -> String = newName) throws -> [String] {
        for name in existing {
            var info = stat()
            guard lstat(root.appendingPathComponent(name).path, &info) == 0, info.st_mode & S_IFMT == S_IFDIR else {
                throw CoreError.Store(message: "Restore the missing profile folder “\(name)” in User Data, then click Retry.")
            }
        }
        var names: [String] = []
        do {
            for _ in 0..<count {
                let occupied = registered + names
                var attempts = 0
                while true {
                    guard attempts < 8 else { throw CoreError.Store(message: "Could not find an unused profile directory.") }
                    attempts += 1
                    let name = next()
                    if occupied.contains(where: { $0.caseInsensitiveCompare(name) == .orderedSame }) { continue }
                    if try makeDirectory(name, in: root, registered: occupied) {
                        names.append(name)
                        break
                    }
                }
            }
            do {
                for name in names { try verify(name, in: root, registered: registered) }
            } catch {
                throw CoreError.Store(message: "A new profile folder disappeared or is no longer empty. Retry will create fresh folders.")
            }
            return names
        } catch {
            for name in names { rmdir(root.appendingPathComponent(name).path) }
            throw error
        }
    }

    package static func verify(_ name: String, in root: URL, registered: [String]) throws {
        let directory = try unused(name, in: root, registered: registered)
        var info = stat()
        guard lstat(directory.path, &info) == 0, info.st_mode & S_IFMT == S_IFDIR,
              (try? FileManager.default.contentsOfDirectory(atPath: directory.path))?.isEmpty == true else {
            throw CoreError.Store(message: "The profile folder is no longer empty. Choose Change, then Create a New Profile.")
        }
    }
}
