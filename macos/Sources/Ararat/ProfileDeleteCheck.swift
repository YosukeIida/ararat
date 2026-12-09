import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

@MainActor
final class ProfileDeleteCheck {
    private let runtime: Runtime
    private let host: any ARWindowHostAPI
    private let fixture: ProfileDeleteFixture
    private let deletion: ProfileDeletion
    private let server: PromptFixtureServer
    private var port: UInt16?
    private var serverError: String?
    private var conditions: [String: Bool] = [:]
    private var step = "setup"
    private let target = ProfileDeleteFixture.target
    private let survivor = ProfileDeleteFixture.survivor
    private let uncreated = ProfileDeleteFixture.uncreated
    private let label = ProfileDeleteFixture.displayName
    private let survivorSpaceName = "Survivor Space"
    private let survivorTitle = "Survivor ready"
    private let targetTitle = "Target ready"
    private let cookieTitle = "Profile deletion cookie present"
    private let username = "survivor-fixture"
    private let website = "https://profiledelete.invalid/"
    private let storedPassword = "fixture-only-password"
    private let extensionName = "Profile deletion fixture extension"
    private var settings: SettingsWindowController? { runtime.settings }
    private var probe: SettingsCheckProbe? { settings?.checkProbe() }
    private var window: NSWindow? { settings?.window }
    private var files: FileManager { .default }

    static func run(_ runtime: Runtime, host: any ARWindowHostAPI, arguments: [String]) async {
        do {
            let fixture = try ProfileDeleteFixture(arguments: arguments)
            guard let deletion = Launcher.profileDeletion, URL(fileURLWithPath: deletion.path).resolvingSymlinksInPath().path == fixture.database.path,
                  let workspace = runtime.workspace else { throw ProfileDeleteFixture.Failure("workspace unavailable") }
            let check = try ProfileDeleteCheck(runtime: runtime, host: host, fixture: fixture, deletion: deletion)
            await check.run(workspace: workspace)
        } catch {
            runtime.finishBrowserCheck(ok: false, values: ["error": String(describing: error)])
        }
    }

    private init(runtime: Runtime, host: any ARWindowHostAPI, fixture: ProfileDeleteFixture,
                 deletion: ProfileDeletion) throws {
        self.runtime = runtime
        self.host = host
        self.fixture = fixture
        self.deletion = deletion
        self.server = try PromptFixtureServer()
    }

    private func run(workspace: WorkspaceAdapter) async {
        var error: String?
        var resumedFrom: String?
        do {
            let source = fixture.scenario == .verify ? try fixture.sourceScenario() : nil
            resumedFrom = source?.rawValue
            server.start { result in
                DispatchQueue.main.async {
                    switch result {
                    case .success(let port): self.port = port
                    case .failure(let error): self.serverError = String(describing: error)
                    }
                }
            }
            try await wait("fixture server") { port != nil }
            try await wait("browser window ready") { host.window().isKeyWindow && !snapshot.spaces.isEmpty }
            if let source {
                try await verifyDeletion()
                try record("relaunch_profile", host.profileDirectory() == survivor)
                if source == .live { try await verifySurvivor() }
                try record("restarted", true)
            } else {
                try await exercise(workspace)
            }
        } catch let failure {
            error = String(describing: failure)
        }
        var result: [String: Any] = ["check": ProfileDeleteFixture.mode, "case": fixture.scenario.rawValue,
                                     "step": step, "conditions": conditions]
        if let resumedFrom { result["from"] = resumedFrom }
        if let error {
            result["error"] = error
            result["snapshot"] = diagnosticSnapshot()
            let name = [fixture.scenario.rawValue, resumedFrom].compactMap { $0 }.joined(separator: "-")
            if let path = runtime.promptScreenScreenshot(NSApp.keyWindow ?? host.window(), name: "profiledelete-\(name)-timeout") {
                result["screenshot"] = path
            }
        }
        server.stop()
        runtime.finishBrowserCheck(ok: error == nil, values: result)
    }

    private func exercise(_ workspace: WorkspaceAdapter) async throws {
        let spaceID = try require(snapshot.spaces.first?.id, "initial space")
        let spaceTitle = "Profile deletion source Space"
        let renamed: WorkspaceSnapshot = try await reply { workspace.renameSpace(id: spaceID, name: spaceTitle, completion: $0) }
        runtime.showWorkspaceEdit(renamed)
        let originalSpace = try require(renamed.spaces.first { $0.id == spaceID }, "renamed initial space")
        runtime.openSettings()
        settings?.checkOpen(paneID: "profiles", shownSpaceID: originalSpace.id)
        try await wait("last profile control") {
            probe?.profileDeleteEnabled(target) == false
                && probe?.profileMarker("profile-delete-last-" + target)?.frame.isEmpty == false
        }
        try record("last_profile_refused", refuses(target))

        try edit { store in
            try store.registerRegularProfiles(directories: [survivor, uncreated])
            for directory in [survivor, uncreated] {
                _ = try store.renameProfile(windowId: runtime.windowID, directory: directory, name: label)
            }
        }
        try await wait("three profile cards") { probe?.profiles.count == 3 }
        try await wait("space refusal") {
            let reason = probe?.profileMarker("profile-delete-spaces-" + target)
            return probe?.profileDeleteEnabled(target) == false && reason?.frame.isEmpty == false
                && reason?.text?.contains(originalSpace.title) == true
        }
        try record("spaces_refused", refuses(target))
        try record("duplicate_profile_cards", [survivor, uncreated].allSatisfy {
            probe?.profileDeleteLabel($0) == "\(label) (\($0))"
        })
        settings?.checkOpen(paneID: "extensions", shownSpaceID: originalSpace.id)
        try await wait("extension selector includes profiles without spaces") {
            Set(probe?.extensionProfiles ?? []) == Set([target, survivor, uncreated])
        }
        try record("extensions_include_uncreated", !profileExists(uncreated))

        settings?.checkOpen(paneID: "profiles", shownSpaceID: originalSpace.id)
        try await press("New Space in profile…") { probe?.clickProfileControl("profile-new-space-" + target) == true }
        let createSheet = try await sheet("new Space sheet")
        try await press("Space name") { probe?.clickProfileControl("profile-space-name", in: createSheet) == true }
        try await wait("Space name field focused") {
            createSheet.isKeyWindow && (createSheet.firstResponder as? NSTextView)?.isFieldEditor == true
        }
        runtime.promptScreenKey(createSheet, code: 1, characters: survivorSpaceName)
        try await press("Create Space") { probe?.clickProfileControl("profile-create-space", in: createSheet) == true }
        try await wait("survivor Space created without switching") {
            snapshot.spaces.contains { $0.title == survivorSpaceName && $0.profileName == survivor }
                && snapshot.shownSpaceId == originalSpace.id && window?.attachedSheet == nil
        }
        let keep = try require(snapshot.spaces.first { $0.profileName == survivor }, "survivor Space").id
        try record("space_created_in_survivor", true)
        try await press("Manage Spaces") { probe?.clickProfileControl("profile-manage-spaces-" + target) == true }
        try await wait("Manage Spaces opened") { probe?.pageID == "spaces" }

        try edit { store in
            for (directory, title) in [(target, "Target archive"), (survivor, "Survivor archive")] {
                _ = try store.archiveLittleWindow(windowId: runtime.windowID, profile: directory,
                                                  url: website + directory.replacingOccurrences(of: " ", with: "-"), title: title)
            }
        }
        runtime.switchWorkspaceSpace(keep)
        try await wait("survivor space selected") { runtime.snapshot.shownSpaceId == keep }
        let edited: WorkspaceSnapshot = try await reply { workspace.deleteSpace(id: originalSpace.id, completion: $0) }
        runtime.showWorkspaceEdit(edited)
        try await wait("Default has no spaces") { snapshot.spaces.map(\.id) == [keep] }
        try seedRules()

        try await confirm(uncreated, cancelWithReturn: true)
        try record("return_cancels", snapshot.profiles.contains { $0.directory == uncreated } && deletion.state == .idle)
        try await confirm(uncreated)
        try await outcome(.deleted(uncreated))
        try record("uncreated_deleted", !profileExists(uncreated) && !snapshot.profiles.contains { $0.directory == uncreated })

        try await openSurvivorPage(url: "data:text/html;base64," + Data("<title>\(survivorTitle)</title>".utf8).base64EncodedString(), title: survivorTitle)
        let survivorTab = try require(tabs(host).first { $0.title == survivorTitle }, "survivor tab")
        let survivorItem = try require(survivorTab.itemId, "survivor split item")
        runtime.addSplitView(survivorItem)
        try await wait("survivor split ready") { try store { $0.splitLayout(itemId: survivorItem) } != nil }
        let split = try store { $0.splitLayout(itemId: survivorItem) }
        try await openLittle(title: "Target Little ready")
        try await openTab(in: target, title: targetTitle)
        let targetTab = try require(tabs(host).first { $0.title == targetTitle }, "target tab")
        let before = host.checkProfileState()["browsers"] as? [[String: Any]] ?? []
        try record("mixed_window_seeded", Set(before.compactMap { $0["profile"] as? String }).isSuperset(of: [target, survivor]))

        if fixture.scenario == .live {
            try await exerciseLive(targetTab: targetTab)
            try record("split_preserved_on_refusal", try store { $0.splitLayout(itemId: survivorItem) } == split)
        }
        let stalePasswords = try require(runtime.passwordsHandle(profile: target), "target password store")
        try await wait("target password store ready") { await passwordRows(stalePasswords) != nil }
        try await confirm(target, rules: 3)
        if fixture.scenario == .live {
            try await wait("download holds deletion again") { deletion.state == .running(target, .downloads) }
            server.finishProfileDeleteDownload()
            try await wait("beforeunload after download") { deletion.state == .running(target, .beforeUnload) }
            try await press("Leave Page") { runtime.clickScreenDialog(stay: false) }
        }
        try await outcome(.deleted(target))
        try record("crash_checkpoint_not_requested", fixture.scenario == .live)
        try await verifyDeletion()
        try await wait("mixed window kept its original survivor") {
            host.window().isVisible && tabs(host).contains { $0.liveId == survivorTab.liveId }
                && !tabs(host).contains { $0.liveId == targetTab.liveId }
        }
        try record("mixed_window_survives", true)
        try record("survivor_split_preserved", try store { $0.splitLayout(itemId: survivorItem) } == split)
        try await wait("target private and Little Window closed") {
            targetPrivate == nil && targetLittle == nil
        }
        try record("private_and_little_closed", true)
        let staleState = await boundedReply("stale target password callback") { done in
            stalePasswords.snapshot { state, _ in done(state) }
        }
        try record("stale_passwords_invalidated", staleState == .failed && absent())
        try record("archive_cleanup", snapshot.archive.map(\.title) == ["Survivor archive"])
        try await verifyNoRecreation()
        try await verifySurvivor()
    }

    private func exerciseLive(targetTab: any ARTabAPI) async throws {
        let targetPopup = try require(runtime.popups.first { $0.littleWindow?.profileName == target }?.host, "target Little Window host")
        targetPopup.checkCreateIncognito()
        try await wait("target private window ready") { targetPrivate?.isVisible == true }
        try record("target_windows_seeded", targetLittle?.isVisible == true && targetPrivate?.isVisible == true)

        let prior = (runtime.snapshot.shownSpaceId, runtime.snapshot.selectedId)
        targetTab.prepareCheckBeforeUnload()
        try await wait("beforeunload fixture armed") { targetTab.checkHasBeforeUnload() }
        try await confirm(target, rules: 3)
        try await wait("beforeunload awaiting answer") { deletion.state == .running(target, .beforeUnload) }
        try await press("Stay on Page") { runtime.clickScreenDialog(stay: true) }
        try await outcome(.cancelled(target))
        try record("beforeunload_refused", deletion.pending == nil && profileExists(target)
            && runtime.isRegisteredProfile(target) && targetLittle?.isVisible == true && targetPrivate?.isVisible == true
            && runtime.snapshot.shownSpaceId == prior.0 && runtime.snapshot.selectedId == prior.1
            && tabs(host).contains { $0.liveId == targetTab.liveId && $0.title == targetTitle })

        try await openSurvivorPage(path: "/profiledelete-cookie-set", title: "Profile deletion cookie set")
        try await openSurvivorPage(path: "/profiledelete-cookie-read", title: cookieTitle)
        try await seedSurvivorSecrets()
        try record("survivor_data_seeded", true)

        let downloadFolder = fixture.root.appendingPathComponent("saved")
        try files.createDirectory(at: downloadFolder, withIntermediateDirectories: false)
        EngineDownloadSettingsHost.apply(DownloadDevice(directory: downloadFolder.path, askWhereToSave: false))
        let little = try require(runtime.popups.first { $0.littleWindow?.profileName == target }?.host, "target Little Window host")
        little.checkNavigate(try fixtureURL("/profiledelete-download"), disposition: "current")
        try await wait("target download active") { little.checkInProgressDownloadCount() == 1 }
        try await confirm(target, rules: 3)
        try await wait("downloads banner with Cancel") {
            deletion.state == .running(target, .downloads) && probe?.profileDeletionState == .running(target, .downloads, canCancel: true)
                && probe?.profileMarker("profile-delete-cancel-" + target)?.frame.isEmpty == false
        }
        try record("download_held", deletion.pending == nil && little.checkInProgressDownloadCount() == 1)
        try await press("Cancel") { probe?.clickProfileControl("profile-delete-cancel-" + target) == true }
        try await outcome(.cancelled(target))
        try record("download_wait_cancelled", little.checkInProgressDownloadCount() == 1 && runtime.isRegisteredProfile(target))
    }

    private func verifyDeletion() async throws {
        try await wait("Default unregistered and disk directory removed", timeout: 38) {
            deletion.pending == nil && !profileExists(target)
                && chromiumDirectories()?.contains(survivor) == true
                && chromiumDirectories()?.contains(target) == false
                && snapshot.profiles.map(\.directory) == [survivor]
        }
        try record("default_deleted", !profileExists(uncreated))
        let routing = try store { $0.routing() }
        try record("routes_cleaned", routing.rules.map(\.id) == ["unrelated"]
            && routing.default == .littleWindow(.named(survivor)))
        try record("only_survivor_archive", snapshot.archive.map(\.title) == ["Survivor archive"])
        runtime.openSettings()
        settings?.checkOpen(paneID: "profiles", shownSpaceID: snapshot.shownSpaceId)
        try await wait("Profiles removes both deleted IDs") { probe?.profiles.map(\.directory) == [survivor] }
        settings?.checkOpen(paneID: "extensions", shownSpaceID: snapshot.shownSpaceId)
        try await wait("Extensions removes both deleted IDs") { probe?.extensionProfiles == [survivor] }
        try record("settings_lists_cleaned", true)
        window?.close()
    }

    private func verifyNoRecreation() async throws {
        let staleEngine = try require(staleSearchEngine, "stale search engine ID")
        let search = EngineSearchEngineSettingsHost.shared
        let staleAccepted = await boundedReply("stale search choice") {
            search.setDefaultSearchEngine(profile: target, id: staleEngine, completion: $0)
        }
        try record("stale_search_blocked", staleAccepted == false && absent())
        let query = "profiledelete fixture"
        let searchPort = try require(port, "fixture server port")
        try await wait("survivor search fixture installed") {
            host.profileDirectory() == survivor && host.checkUseSearchSuggestionFixture(searchPort)
        }
        runtime.openCommandBar(.newTab)
        try await wait("search command bar ready") { runtime.commandPresenter?.controller.isOpen == true }
        let command = try require(runtime.commandPresenter?.controller, "search command bar")
        command.update(query: query)
        try await wait("search command ready") { command.localRowCount > 0 }
        command.commit(forceNewTab: false)
        try await wait("search reached loopback") { server.suggestRequests().searches.contains(query) }
        try record("survivor_search_no_recreation", absent())

        let external = try fixtureURL("/profiledelete-cookie-read?external")
        runtime.openURLs([(external, true)])
        try await wait("external link routed to survivor") {
            runtime.externalURLs.isEmpty && !runtime.openingExternalURL && runtime.popups.contains {
                $0.littleWindow?.profileName == survivor && tabs($0.host).contains { $0.url == external }
            }
        }
        try record("external_link_no_recreation", absent())
        runtime.popups.first { $0.littleWindow?.profileName == survivor && tabs($0.host).contains { $0.url == external } }?
            .littleWindow?.close(archive: false)

        let arc = fixture.root.appendingPathComponent("arc")
        try ArcFaviconCheck.writeDatabase(arc, profile: target, pages: [website])
        try ArcDataImportCheck.writeHistoryFixture(arc.appendingPathComponent("User Data/Default"))
        let json = #"{"sidebar":{"containers":[{},{"spaces":["deleted-arc-space",{"id":"deleted-arc-space","title":"Deleted Arc Space","profile":{"default":true},"containerIDs":["pinned","deleted-pinned","unpinned","deleted-today"]}],"items":[]}]}}"#
        try json.write(to: arc.appendingPathComponent("StorableSidebar.json"), atomically: true, encoding: .utf8)
        let model = try require(runtime.arcImportModel(directory: arc, detector: OnboardingFixtures.FixtureSourceDetector()), "data-only importer")
        let onboarding = OnboardingWindowController(model: model)
        onboarding.open()
        defer { onboarding.close() }
        try record("data_import_choices_opened", onboarding.checkClick("onboarding-next") && onboarding.checkClick("onboarding-next"))
        try await wait("data-only choices ready") { model.canImport }
        model.setImportChoice(.workspace, enabled: false)
        model.setImportChoice(.passwords, enabled: false)
        try record("data_only_submitted", model.importChoices == [.history] && onboarding.checkClick("onboarding-next"))
        try await wait("data-only import finished") { model.stage == .defaultBrowser || model.stage == .done }
        try record("data_only_no_recreation", model.lines.contains { $0.id == "profile-skipped-" + target } && absent())
    }

    private var staleSearchEngine: String?

    private func seedSurvivorSecrets() async throws {
        let engines = await boundedReply("target search candidates") { done in
            EngineSearchEngineSettingsHost.shared.searchEngines(profile: target, completion: done)
        }
        staleSearchEngine = try require(engines?.first(where: { !$0.selected })?.id, "target search choice")
        let passwords = try require(runtime.passwordsHandle(profile: survivor), "survivor password store")
        try await wait("password store ready") { await passwordRows(passwords) != nil }
        let buffer = Array(storedPassword.utf16)
        try record("password_fixture_written", buffer.withUnsafeBufferPointer {
            passwords.addWebsite(website, username: username, password: $0.baseAddress!, length: UInt($0.count))
        })
        let path = fixture.root.appendingPathComponent("extension")
        try files.createDirectory(at: path, withIntermediateDirectories: false)
        let manifest = #"{"name":"Profile deletion fixture extension","version":"1.0","manifest_version":3,"action":{"default_title":"Fixture"}}"#
        try manifest.write(to: path.appendingPathComponent("manifest.json"), atomically: true, encoding: .utf8)
        let status = await boundedReply("unpacked extension load") {
            EngineExtensionSettingsHost.shared.checkLoadUnpacked(profile: survivor, path: path.path, completion: $0)
        }
        try record("extension_fixture_installed", status == "loaded")
        try await verifySecrets()
    }

    private func verifySurvivor() async throws {
        try await openSurvivorPage(path: "/profiledelete-cookie-read?verify", title: cookieTitle)
        try record("survivor_cookie_preserved", true)
        try await verifySecrets()
        let saved = fixture.root.appendingPathComponent("saved/profiledelete.bin")
        try record("saved_file_preserved", (try? Data(contentsOf: saved)) == Data(repeating: 65, count: 8192))
    }

    private func verifySecrets() async throws {
        let passwords = try require(runtime.passwordsHandle(profile: survivor), "survivor password store")
        var row: (any ARPasswordRowAPI)?
        try await wait("survivor password still present") {
            row = await passwordRows(passwords)?.first { $0.username == username && $0.website == website }
            return row != nil
        }
        let rowID = try require(row?.rowID, "survivor password row")
        let matches = await boundedReply("survivor fixture password bytes") { done in
            passwords.revealRow(rowID) { buffer, length in
                done(buffer.map { UnsafeBufferPointer(start: $0, count: Int(length)).elementsEqual(self.storedPassword.utf16) } ?? false)
            }
        }
        try record("survivor_password_preserved", matches == true)
        try await wait("survivor extension still enabled") {
            EngineExtensionSettingsHost.shared.extensions(profile: survivor).rows.contains { $0.name == extensionName && $0.enabled }
        }
        try record("survivor_extension_preserved", true)
    }

    private func passwordRows(_ handle: any ARPasswordsAPI) async -> [any ARPasswordRowAPI]? {
        await boundedReply("read password store") { done in
            handle.snapshot { state, rows in done(state == .ready ? rows : nil) }
        } ?? nil
    }

    private func seedRules() throws {
        try edit { store in
            let targetRoute = Destination.littleWindow(.default)
            let otherRoute = Destination.littleWindow(.named(survivor))
            for (id, owner, destination) in [
                ("owned", Profile.default, otherRoute), ("targeted", .named(survivor), targetRoute),
                ("both", .default, targetRoute), ("unrelated", .named(survivor), otherRoute)
            ] {
                _ = try store.addRule(windowId: runtime.windowID, rule: Rule(id: id,
                    conditions: [UrlCondition(style: .equals, text: "https://profiledelete.invalid/" + id)],
                    destination: destination, profile: owner))
            }
            _ = try store.setDefaultDestination(windowId: runtime.windowID, destination: targetRoute)
        }
    }

    private func confirm(_ directory: String, rules: Int = 0, cancelWithReturn: Bool = false) async throws {
        runtime.openSettings()
        settings?.checkOpen(paneID: "profiles", shownSpaceID: snapshot.shownSpaceId)
        try await wait("ready delete control \(directory)") {
            window?.isKeyWindow == true && probe?.profileDeleteEnabled(directory) == true
        }
        try await press("Delete Profile… " + directory) { probe?.clickProfileControl("profile-delete-" + directory) == true }
        let alert = try await sheet("delete confirmation \(directory)")
        let text = alert.contentView.map(textValues) ?? []
        let profile = try require(snapshot.profiles.first { $0.directory == directory }, "confirmation profile")
        try record("confirmation_" + directory, text.contains { $0.contains("Delete profile ‘\(profile.name)’") }
            && text.contains { $0.contains("Air Traffic Control: \(rules)") && $0.contains("Saved files stay")
                && (directory != uncreated || cancelWithReturn == false || $0.contains("Profile directory: " + directory)) }
            && alert.defaultButtonCell?.title == "Cancel")
        if cancelWithReturn {
            try await press("Return defaults to Cancel") {
                guard alert.isKeyWindow, let key = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: alert.windowNumber,
                    context: nil, characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 36)
                else { return false }
                NSApp.postEvent(key, atStart: false)
                return true
            }
        } else {
            try await press("Delete Profile") { pressSheetButton(alert, title: "Delete Profile") }
        }
        try await wait("confirmation dismissed") { window?.attachedSheet == nil }
    }

    private func textValues(_ view: NSView) -> [String] {
        (view as? NSTextField).map { [$0.stringValue] } ?? view.subviews.flatMap(textValues)
    }

    private func press(_ label: String, action: () -> Bool) async throws {
        try await wait("traceClick " + label) { action() }
        trace("traceClick \(label)")
    }

    private func sheet(_ name: String) async throws -> NSWindow {
        try await wait(name) { window?.attachedSheet?.isVisible == true }
        return try require(window?.attachedSheet, name)
    }

    private func outcome(_ expected: ProfileDeletion.State) async throws {
        try await wait("deletion outcome \(expected)", timeout: 38) {
            if case .failed(_, let reason) = deletion.state { throw ProfileDeleteFixture.Failure(reason) }
            return deletion.state == expected
        }
    }

    private func openTab(in directory: String, title: String) async throws {
        let id = UUID().uuidString
        let content = Data("<title>\(title)</title>".utf8).base64EncodedString()
        let url = "data:text/html;base64," + content
        try await wait(title + " request") {
            host.openURL(url, commandId: id, itemId: id, profile: directory, external: false, untrusted: false, historyStamp: 0)
        }
        try await wait(title + " loaded") { tabs(host).contains { $0.title == title && !$0.isLoading } }
    }

    private func openLittle(title: String) async throws {
        let content = Data("<title>\(title)</title>".utf8).base64EncodedString()
        runtime.openLittleWindow(url: "data:text/html;base64," + content, profile: target)
        try await wait(title + " loaded") {
            runtime.popups.contains { $0.littleWindow?.profileName == target && tabs($0.host).contains { $0.title == title && !$0.isLoading } }
        }
    }

    private func openSurvivorPage(path: String, title: String) async throws {
        try await openSurvivorPage(url: fixtureURL(path), title: title)
    }

    private func openSurvivorPage(url: String, title: String) async throws {
        let workspace = try require(runtime.workspace, "survivor workspace")
        let change: WorkspaceAdapter.Change = try await reply { workspace.createTab(url: url, completion: $0) }
        let id = try require(change.id, "survivor tab id")
        runtime.showAndSelect(.success(change.snapshot), selectedItem: id)
        try await wait(title) {
            host.profileDirectory() == survivor && host.activeItemId() == id
                && tabs(host).contains { $0.itemId == id && $0.title == title && !$0.isLoading }
        }
    }

    private func tabs(_ host: (any ARWindowHostAPI)?) -> [any ARTabAPI] {
        host?.tabs() as? [any ARTabAPI] ?? []
    }

    private var targetLittle: NSWindow? {
        runtime.popups.first { $0.littleWindow?.profileName == target && $0.host != nil }?.host?.window()
    }

    private var targetPrivate: NSWindow? {
        runtime.windowTree.first { $0.isPrivateWindow && $0.privateProfile == target }?.host?.window()
    }

    private func fixtureURL(_ path: String) throws -> String {
        "http://127.0.0.1:\(try require(port, "fixture server port"))" + path
    }

    private func profileExists(_ directory: String) -> Bool {
        files.fileExists(atPath: fixture.profile.appendingPathComponent(directory).path)
    }

    private func chromiumDirectories() -> Set<String>? {
        let path = fixture.profile.appendingPathComponent("Local State")
        guard let data = try? Data(contentsOf: path),
              let state = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let profile = state["profile"] as? [String: Any],
              let registry = profile["info_cache"] as? [String: Any] else { return nil }
        return Set(registry.keys)
    }

    private func absent() -> Bool {
        [target, uncreated].allSatisfy { !profileExists($0) && !runtime.isRegisteredProfile($0) }
    }

    private var snapshot: WorkspaceSnapshot {
        (try? store { $0.snapshot(windowId: runtime.windowID) }) ?? runtime.snapshot
    }

    private func refuses(_ directory: String) -> Bool {
        (try? deletion.preview(directory: directory)) == nil
    }

    private func store<T>(_ body: (WorkspaceStore) throws -> T) throws -> T {
        try deletion.session.queue.sync { try body(require(deletion.session.store, "fixture workspace")) }
    }

    private func edit(_ body: (WorkspaceStore) throws -> Void) throws {
        try store(body)
        runtime.adapter?.refresh()
    }

    private func diagnosticSnapshot() -> [String: Any] {
        let settingsProbe = probe
        let attachedSheet = window?.attachedSheet
        let ids = ["profile-delete-", "profile-delete-last-", "profile-delete-spaces-", "profile-new-space-",
                   "profile-manage-spaces-", "profile-delete-cancel-"].flatMap { prefix in
            [target, survivor, uncreated].map { prefix + $0 }
        }
        var markers: [String: Any] = [:]
        for id in ids {
            markers[id] = markerSnapshot(settingsProbe?.profileMarker(id))
        }
        for id in ["profile-space-name", "profile-create-space"] {
            markers[id] = markerSnapshot(attachedSheet.flatMap { settingsProbe?.profileMarker(id, in: $0) })
        }
        return ["state": String(describing: deletion.state), "pending": String(describing: deletion.pending),
         "profiles": snapshot.profiles.map(\.directory), "chromium_profiles": chromiumDirectories()?.sorted() ?? [],
         "spaces": snapshot.spaces.map(\.profileName), "windows": NSApp.windows.filter(\.isVisible).map(\.title),
         "host": host.checkProfileState(), "settings": settingsProbe?.pageID ?? "", "markers": markers,
         "key_window": NSApp.keyWindow?.title as Any? ?? NSNull(),
         "sheet_text": attachedSheet?.contentView.map(textValues) ?? [],
         "sheet_first_responder": attachedSheet?.firstResponder.map { NSStringFromClass(type(of: $0)) } as Any? ?? NSNull(),
         "tabs": tabs(host).map { ["title": $0.title, "url": $0.url, "loading": $0.isLoading] }]
    }

    private func markerSnapshot(_ marker: (frame: NSRect, enabled: Bool, text: String?)?) -> Any {
        guard let marker else { return NSNull() }
        let frame = marker.frame
        return ["frame": ["x": frame.minX, "y": frame.minY, "width": frame.width, "height": frame.height],
                "enabled": marker.enabled, "text": marker.text as Any? ?? NSNull()] as [String: Any]
    }

    private func trace(_ message: String) {
        FileHandle.standardError.write(Data("ararat-trace: profiledelete \(message)\n".utf8))
    }

    private func record(_ name: String, _ result: Bool) throws {
        conditions[name] = result
        trace("\(name)=\(result)")
        guard result else { throw ProfileDeleteFixture.Failure(name) }
    }

    private func require<T>(_ value: T?, _ name: String) throws -> T {
        guard let value else { throw ProfileDeleteFixture.Failure(name) }
        return value
    }

    private func wait(_ name: String, timeout: Int = 10, until ready: () async throws -> Bool) async throws {
        step = name
        trace("wait \(name)")
        let deadline = ContinuousClock.now + .seconds(timeout)
        while !(try await ready()) {
            if let serverError { throw ProfileDeleteFixture.Failure(serverError) }
            guard ContinuousClock.now < deadline else { throw ProfileDeleteFixture.Failure("timed out: \(name)") }
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    private func reply<T>(_ start: (@escaping (Result<T, Error>) -> Void) -> Void) async throws -> T {
        let result = await boundedReply("workspace reply", start)
        return try require(result, "workspace reply").get()
    }

    private func boundedReply<T>(_ name: String, _ start: (@escaping (T) -> Void) -> Void) async -> T? {
        var value: T?
        start { value = $0 }
        try? await wait(name, timeout: 4) { value != nil }
        return value
    }
}
