import AraratKit
import Darwin
import Foundation

struct ProfileDeleteFixture {
    enum Scenario: String, CaseIterable {
        case live, verify
        case intent, drained, unregistered, removed, finished
    }

    static let mode = "profiledelete"
    static let modeArgument = "--ararat-check=" + mode
    static let caseArgument = "--ararat-profiledelete-case="
    static let survivor = "Profile 1"
    static let uncreated = "Profile 2"
    static let target = "Default"
    static let displayName = "Deletion fixture"
    static let arcSidebar = """
    {"sidebar":{"containers":[{"spaces":[
      "deleted-arc-space",{"title":"Deleted Arc Space","profile":{"default":true},"containerIDs":["pinned","deleted-pinned","unpinned","deleted-today"]}
    ],"items":[
      "deleted-pinned",{"data":{"itemContainer":{}}},
      "deleted-today",{"data":{"itemContainer":{}}}
    ]}]}}
    """

    let root: URL
    let scenario: Scenario
    var profile: URL { root.appendingPathComponent("profile") }
    var database: URL { root.appendingPathComponent("db.sqlite") }
    var token: URL { root.appendingPathComponent("profiledelete-fixture") }
    private var archiveEvidence: URL { root.appendingPathComponent("expected-archive.json") }

    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ description: String) { self.description = description }
    }

    static func prepareLaunch(arguments: [String]) throws -> Scenario? {
        guard arguments.contains(modeArgument) else { return nil }
        let fixture = try Self(arguments: arguments)
        _ = try fixture.prepare()
        return fixture.scenario
    }

    init(arguments: [String], temporaryRoots: [String] = [NSTemporaryDirectory(), "/tmp"]) throws {
        let args = Array(arguments.dropFirst())
        func argument(_ prefix: String) -> String? {
            let matches = args.filter { $0.hasPrefix(prefix) }
            return matches.count == 1 ? String(matches[0].dropFirst(prefix.count)) : nil
        }
        guard let stage = argument(Self.caseArgument), let scenario = Scenario(rawValue: stage),
              let profile = argument("--user-data-dir="), let db = argument("--ararat-db="),
              profile.hasPrefix("/"), db.hasPrefix("/"),
              args.count == 6, Set(args) == [
                Self.modeArgument, Self.caseArgument + stage, "--user-data-dir=" + profile,
                "--ararat-db=" + db, "--use-mock-keychain", "--disable-features=SystemNotifications,AsyncDns"
              ] else { throw Failure("invalid check arguments") }

        let folder = URL(fileURLWithPath: profile).deletingLastPathComponent().resolvingSymlinksInPath()
        let parents = temporaryRoots.map { URL(fileURLWithPath: $0).resolvingSymlinksInPath().path }
        guard parents.contains(folder.deletingLastPathComponent().path),
              folder.lastPathComponent.hasPrefix("ararat-profiledelete."),
              URL(fileURLWithPath: profile).resolvingSymlinksInPath().path == folder.appendingPathComponent("profile").path,
              URL(fileURLWithPath: db).resolvingSymlinksInPath().path == folder.appendingPathComponent("db.sqlite").path
        else { throw Failure("use profile and db.sqlite in one dedicated temporary directory") }
        self.root = folder
        self.scenario = scenario
    }

    func prepare() throws -> Scenario {
        if scenario != .verify {
            guard try FileManager.default.contentsOfDirectory(atPath: root.path).isEmpty else {
                throw Failure("fresh cases need an empty temporary directory")
            }
            try Data(scenario.rawValue.utf8).write(to: token, options: .withoutOverwriting)
            return scenario
        }
        let source = try sourceScenario()
        let store = try WorkspaceStore.open(path: database.path)
        let pending = [.intent, .drained, .unregistered, .removed].contains(source)
        guard store.blockedProfileDirectories().contains(Self.target),
              pending ? store.pendingProfileDeletion() == PendingProfileDeletion(directory: Self.target, fallback: Self.survivor)
                      : store.pendingProfileDeletion() == nil
        else { throw Failure("the workspace was not left at the expected deletion checkpoint") }
        if source == .removed {
            let data = try Data(contentsOf: profile.appendingPathComponent("Local State"))
            let state = try JSONSerialization.jsonObject(with: data) as? NSDictionary
            guard !FileManager.default.fileExists(atPath: profile.appendingPathComponent(Self.target).path),
                  state?.value(forKeyPath: "profile.info_cache.Default") is NSDictionary,
                  state?.value(forKeyPath: "ararat.profile_deletions.Default.marked") as? Bool == false
            else { throw Failure("expected Default to be absent but still registered and unmarked") }
        }
        return source
    }

    func sourceScenario() throws -> Scenario {
        guard token.resolvingSymlinksInPath().path == token.path,
              (try token.resourceValues(forKeys: [.isRegularFileKey])).isRegularFile == true,
              (try database.resourceValues(forKeys: [.isRegularFileKey])).isRegularFile == true,
              let source = Scenario(rawValue: try String(contentsOf: token, encoding: .utf8)),
              source != .verify else { throw Failure("missing fixture from the first launch") }
        return source
    }

    func recordArchive(_ entries: [ArchiveEntry]) throws {
        let urls = Dictionary(uniqueKeysWithValues: entries.map { ($0.id, $0.url) })
        try JSONEncoder().encode(urls).write(to: archiveEvidence, options: .withoutOverwriting)
    }

    func preservesArchive(_ entries: [ArchiveEntry]) throws -> Bool {
        let expected = try JSONDecoder().decode([String: String].self, from: Data(contentsOf: archiveEvidence))
        return expected.count == 2 && expected.allSatisfy { id, url in
            entries.filter { $0.id == id && $0.url == url }.count == 1
        }
    }

    static func crashIfSelected(_ checkpoint: Scenario, scenario: Scenario?, directory: String) {
        guard directory == target, scenario == checkpoint else { return }
        FileHandle.standardError.write(Data("ararat-trace: profiledelete checkpoint=\(checkpoint.rawValue)\n".utf8))
        kill(getpid(), SIGKILL)
    }
}
