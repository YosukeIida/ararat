import AppKit
import AraratKit
import Foundation
import Testing
@testable import Ararat

private final class ProfileDeleteTextWindow: NSWindow {
    override var isKeyWindow: Bool { true }
}

private final class ProfileDeleteTrackingMenu: NSMenu {
    override func cancelTracking() {
        NotificationCenter.default.post(name: NSMenu.didEndTrackingNotification, object: self)
    }
}

struct ProfileDeleteFixtureTests {
    @Test func arcPreviewContainsOnlyTheDeletedProfile() throws {
        let result = try importArcSidebar(json: ProfileDeleteFixture.arcSidebar, windowsJson: nil, keyBindingsJson: nil,
                                          linkRoutingJson: nil, ownerProfile: nil, localStateJson: nil)
        #expect(result.snapshot.spaces.map(\.id) == ["deleted-arc-space"])
        #expect(result.faviconProfiles.map(\.directory) == [ProfileDeleteFixture.target])
    }

    @Test @MainActor func targetsTheImportCheckboxIndicatorInWideRows() throws {
        _ = NSApplication.shared
        let window = ProfileDeleteTextWindow(contentRect: NSRect(x: 0, y: 0, width: 320, height: 80),
                                             styleMask: [.titled], backing: .buffered, defer: false)
        let root = try #require(window.contentView)
        for title in ["Workspace", "Passwords"] {
            let button = NSButton(checkboxWithTitle: title, target: nil, action: nil)
            button.frame = NSRect(x: 10, y: 10, width: 240, height: 28)
            button.identifier = NSUserInterfaceItemIdentifier("onboarding-choice-" + title)
            button.state = .on
            root.addSubview(button)
            root.layoutSubtreeIfNeeded()
            let rect = ProfileDeleteCheck.buttonClickRect(button)
            try #require(!rect.isEmpty)
            #expect(button.bounds.contains(rect))
            let titleRect = try #require(button.cell).titleRect(forBounds: button.bounds)
            #expect(rect.midX < titleRect.minX)
            #expect(!rect.contains(NSPoint(x: button.bounds.midX, y: button.bounds.midY)))
            button.removeFromSuperview()
        }
    }

    @Test @MainActor func readsVisibleMenuItemsAndWaitsForThatMenuToClose() async throws {
        let center = NotificationCenter.default
        for titles in [["Default", "Work (Profile 1)", "Work (Profile 2)"], ["Work"]] {
            let menu = ProfileDeleteTrackingMenu()
            for title in titles { menu.addItem(withTitle: title, action: nil, keyEquivalent: "") }
            menu.addItem(.separator())
            menu.addItem(withTitle: "Hidden", action: nil, keyEquivalent: "").isHidden = true
            var captured: [String]?
            try await ProfileDeleteCheck.readTrackingMenu(click: {
                center.post(name: NSMenu.didBeginTrackingNotification, object: menu)
            }, observed: { captured = $0 }, waitForEnd: { ended in
                center.post(name: NSMenu.didEndTrackingNotification, object: NSMenu())
                #expect(!ended())
                waitUntil(in: .eventTracking) { ended() }
                #expect(ended())
            })
            #expect(captured == titles)
        }
    }

    @Test @MainActor func typesEachFixtureCharacterIntoTheFocusedRenderedField() async throws {
        _ = NSApplication.shared
        let window = ProfileDeleteTextWindow(contentRect: NSRect(x: 0, y: 0, width: 320, height: 80),
                                             styleMask: [.titled], backing: .buffered, defer: false)
        let field = NSTextField(frame: NSRect(x: 8, y: 8, width: 290, height: 24))
        let root = try #require(window.contentView)
        root.addSubview(field)
        let point = field.convert(NSPoint(x: field.bounds.midX, y: field.bounds.midY), to: nil)
        #expect(ProfileDeleteCheck.hitControl(NSTextField.self, at: point, markerSize: field.bounds.size, in: root) === field)
        #expect(ProfileDeleteCheck.hitControl(NSButton.self, at: point, markerSize: field.bounds.size, in: root) == nil)
        let edge = field.convert(NSPoint(x: 12, y: 12), to: nil)
        #expect(ProfileDeleteCheck.hitControl(NSTextField.self, at: edge, markerSize: NSSize(width: 6, height: 6), in: root) == nil)
        field.isEnabled = false
        #expect(ProfileDeleteCheck.hitControl(NSTextField.self, at: point, markerSize: field.bounds.size, in: root) == nil)
        field.isEnabled = true
        for text in ["Survivor Space", "profiledelete fixture"] {
            window.makeFirstResponder(nil)
            field.stringValue = ""
            #expect(window.makeFirstResponder(field))
            try await ProfileDeleteCheck.enterText(text, field: field, in: window, label: "fixture") { character, code, target, flags in
                let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: target.windowNumber, context: nil,
                    characters: character, charactersIgnoringModifiers: character, isARepeat: false, keyCode: code))
                window.sendEvent(event)
            } wait: { step, ready in
                guard ready() else { throw ProfileDeleteFixture.Failure(step + " field=" + field.stringValue) }
            }
            #expect(field.stringValue == text)
        }
    }

    @Test @MainActor func failureCaptureWritesTheProfileDeleteViewTree() throws {
        let path = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let tree = path.appendingPathExtension("json")
        defer { try? FileManager.default.removeItem(at: tree) }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 80, height: 60), styleMask: [.titled], backing: .buffered, defer: true)
        #expect(ScreenViewTree.write(nextTo: path.appendingPathExtension("png").path, name: "timeout", windows: [window],
                                     arguments: [ProfileDeleteFixture.modeArgument]))
        let capture = try #require(JSONSerialization.jsonObject(with: Data(contentsOf: tree)) as? [String: Any])
        #expect(capture["screen"] as? String == "profiledelete")
        #expect((capture["windows"] as? [[String: Any]])?.count == 1)
    }

    @Test @MainActor func mixedWindowRequiresTheLiveTabInItsRegularProfile() {
        let state: [String: Any] = ["browsers": [
            ["profile": "Default", "off_the_record": false, "tabs": []],
            ["profile": "Profile 1", "off_the_record": false, "tabs": [["id": "survivor", "title": "Target ready"]]],
            ["profile": "Default", "off_the_record": true, "tabs": [["id": "private"]]]
        ]]
        #expect(!ProfileDeleteCheck.profileContains("Default", live: "survivor", in: state))
        #expect(!ProfileDeleteCheck.profileContains("Default", live: "private", in: state))
        #expect(ProfileDeleteCheck.profileContains("Profile 1", live: "survivor", in: state))
    }

    @Test(arguments: ProfileDeleteFixture.Scenario.allCases)
    func requiresOneExactFeatureSwitch(_ scenario: ProfileDeleteFixture.Scenario) throws {
        let args = [
            "Ararat", "--ararat-check=profiledelete", "--ararat-profiledelete-case=\(scenario.rawValue)",
            "--user-data-dir=/tmp/ararat-profiledelete.test/profile",
            "--ararat-db=/tmp/ararat-profiledelete.test/db.sqlite", "--use-mock-keychain"
        ]
        let required = "--disable-features=SystemNotifications,AsyncDns"
        for flags in [
            [], ["--disable-features=SystemNotifications"], ["--disable-features=AsyncDns"],
            ["--disable-features=SystemNotifications", "--disable-features=AsyncDns"],
            [required, required], [required + ",Other"], ["--disable-features=AsyncDns,SystemNotifications"],
            ["--enable-features=SystemNotifications,AsyncDns"], [required, "--enable-features=AsyncDns"],
            [required, "--enable-features=AraratProtectedMedia"]
        ] {
            #expect(throws: ProfileDeleteFixture.Failure.self) {
                try ProfileDeleteFixture(arguments: args + flags)
            }
        }
        #expect(try ProfileDeleteFixture(arguments: args + [required]).scenario == scenario)
    }

    @Test func freshFixtureRejectsExistingDataAndForeignPaths() throws {
        let files = FileManager.default
        let root = files.temporaryDirectory.appendingPathComponent("ararat-profiledelete.\(UUID())")
        try files.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? files.removeItem(at: root) }
        let args = [
            "Ararat", "--ararat-check=profiledelete", "--ararat-profiledelete-case=drained",
            "--user-data-dir=\(root.path)/profile", "--ararat-db=\(root.path)/db.sqlite",
            "--use-mock-keychain", "--disable-features=SystemNotifications,AsyncDns"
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
            "--use-mock-keychain", "--disable-features=SystemNotifications,AsyncDns"
        ]
        let initial = try ProfileDeleteFixture(arguments: args)
        #expect(try initial.prepare() == .drained)
        let store = try WorkspaceStore.open(path: initial.database.path)
        try store.registerRegularProfiles(directories: [ProfileDeleteFixture.survivor])
        _ = try store.createSpaceInProfile(windowId: "fixture", name: "Keep", spaceId: "keep",
                                           directory: ProfileDeleteFixture.survivor)
        let intent = try store.previewProfileDeletion(directory: ProfileDeleteFixture.target, registered: [])
        try store.beginProfileDeletion(preview: intent)
        args[2] = "--ararat-profiledelete-case=verify"
        let restart = try ProfileDeleteFixture(arguments: args)
        #expect(try ProfileDeleteFixture.prepareLaunch(arguments: args) == .verify)
        let target = ArchiveEntry(id: "target", title: "Target", url: "https://target.example/", lifecycleChangedAt: 1, tabCount: 1)
        let survivor = ArchiveEntry(id: "survivor", title: "Survivor", url: "https://survivor.example/", lifecycleChangedAt: 2, tabCount: 1)
        try initial.recordArchive([target, survivor])
        #expect(try restart.preservesArchive([survivor, target]))
        #expect(try !restart.preservesArchive([survivor]))
        #expect(try !restart.preservesArchive([survivor, target, target]))
        try Data("removed".utf8).write(to: initial.token)
        let directory = initial.profile.appendingPathComponent("Default")
        try files.createDirectory(at: directory, withIntermediateDirectories: true)
        let state = initial.profile.appendingPathComponent("Local State")
        func writeState(marked: Bool) throws {
            try Data("""
                {"profile":{"info_cache":{"Default":{}}},"ararat":{"profile_deletions":{"Default":{"marked":\(marked)}}}}
                """.utf8).write(to: state)
        }
        try writeState(marked: false)
        #expect(throws: ProfileDeleteFixture.Failure.self) { try restart.prepare() }
        try files.removeItem(at: directory)
        try writeState(marked: true)
        #expect(throws: ProfileDeleteFixture.Failure.self) { try restart.prepare() }
        try writeState(marked: false)
        let pending: [ProfileDeleteFixture.Scenario] = [.intent, .drained, .unregistered, .removed]
        let finished: [ProfileDeleteFixture.Scenario] = [.finished, .live]
        for stage in pending {
            try Data(stage.rawValue.utf8).write(to: initial.token)
            #expect(try restart.prepare() == stage)
        }
        for stage in finished {
            try Data(stage.rawValue.utf8).write(to: initial.token)
            #expect(throws: ProfileDeleteFixture.Failure.self) { try restart.prepare() }
        }
        try store.finishProfileDeletion(directory: ProfileDeleteFixture.target)
        for stage in pending {
            try Data(stage.rawValue.utf8).write(to: initial.token)
            #expect(throws: ProfileDeleteFixture.Failure.self) { try restart.prepare() }
        }
        for stage in finished {
            try Data(stage.rawValue.utf8).write(to: initial.token)
            #expect(try restart.prepare() == stage)
        }
    }
}
