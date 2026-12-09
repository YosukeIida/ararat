import AraratKit
import Foundation
import Testing
@testable import Ararat

struct ProfileDeleteFixtureTests {
    @Test func freshFixtureRejectsExistingDataAndForeignPaths() throws {
        let files = FileManager.default
        let root = files.temporaryDirectory.appendingPathComponent("ararat-profiledelete.\(UUID())")
        try files.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? files.removeItem(at: root) }
        let args = [
            "Ararat", "--ararat-check=profiledelete", "--ararat-profiledelete-case=drained",
            "--user-data-dir=\(root.path)/profile", "--ararat-db=\(root.path)/db.sqlite",
            "--use-mock-keychain", "--disable-features=SystemNotifications"
        ]
        #expect(throws: ProfileDeleteFixture.Failure.self) {
            try ProfileDeleteFixture(arguments: args + ["--user-data-dir=/tmp/another-profile"])
        }
        var differentDatabase = args
        differentDatabase[4] = "--ararat-db=/tmp/another.sqlite"
        #expect(throws: ProfileDeleteFixture.Failure.self) {
            try ProfileDeleteFixture.prepareLaunch(arguments: differentDatabase)
        }
        var singleDashes = args
        singleDashes[1].removeFirst()
        singleDashes[2].removeFirst()
        #expect(try ProfileDeleteFixture.prepareLaunch(arguments: singleDashes) == nil)
        #expect(try files.contentsOfDirectory(atPath: root.path).isEmpty)
        let fixture = try ProfileDeleteFixture(arguments: args)
        #expect(try ProfileDeleteFixture.prepareLaunch(arguments: args) == .drained)
        #expect(throws: ProfileDeleteFixture.Failure.self) { try fixture.prepare() }

        var verify = args
        verify[2] = "--ararat-profiledelete-case=verify"
        #expect(throws: (any Error).self) { try ProfileDeleteFixture(arguments: verify).prepare() }
    }

    @Test func verifyDistinguishesPendingAndCommittedDeletion() throws {
        let files = FileManager.default
        let root = files.temporaryDirectory.appendingPathComponent("ararat-profiledelete.\(UUID())")
        try files.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? files.removeItem(at: root) }
        var args = [
            "Ararat", "--ararat-check=profiledelete", "--ararat-profiledelete-case=drained",
            "--user-data-dir=\(root.path)/profile", "--ararat-db=\(root.path)/db.sqlite",
            "--use-mock-keychain", "--disable-features=SystemNotifications"
        ]
        let initial = try ProfileDeleteFixture(arguments: args)
        #expect(try initial.prepare() == .drained)
        let store = try WorkspaceStore.open(path: initial.database.path)
        try store.registerRegularProfiles(directories: [ProfileDeleteFixture.survivor])
        _ = try store.createSpaceInProfile(windowId: "fixture", name: "Keep", spaceId: "keep",
                                           directory: ProfileDeleteFixture.survivor)
        let intent = try store.previewProfileDeletion(directory: ProfileDeleteFixture.target)
        try store.beginProfileDeletion(preview: intent)
        args[2] = "--ararat-profiledelete-case=verify"
        let restart = try ProfileDeleteFixture(arguments: args)
        #expect(try restart.prepare() == .drained)
        #expect(try ProfileDeleteFixture.prepareLaunch(arguments: args) == .verify)
        try store.finishProfileDeletion(directory: ProfileDeleteFixture.target)
        #expect(throws: ProfileDeleteFixture.Failure.self) { try restart.prepare() }
        try Data("finished".utf8).write(to: initial.token)
        #expect(try restart.prepare() == .finished)
    }
}
