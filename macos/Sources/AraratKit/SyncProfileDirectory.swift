import Foundation

package enum SyncProfileDirectory {
    package static func newName() -> String { "Sync-" + UUID().uuidString }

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
        let directory = try unused(name, in: root, registered: registered)
        guard mkdir(directory.path, 0o700) == 0 else {
            throw CoreError.Store(message: "Could not create an empty profile. Check available space and try again.")
        }
        try verify(name, in: root, registered: registered)
    }

    package static func resume(_ name: String, in root: URL, registered: [String]) throws {
        let directory = try unused(name, in: root, registered: registered)
        var info = stat()
        if lstat(directory.path, &info) != 0 && errno == ENOENT {
            try create(name, in: root, registered: registered)
        } else {
            try verify(name, in: root, registered: registered)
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
