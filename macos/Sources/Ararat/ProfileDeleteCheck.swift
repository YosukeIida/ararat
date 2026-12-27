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
    private var mouseEventNumber = 0
    private var inputs: [[String: Any]] = []
    private var observations: [String: Any] = [:]
    private var onboarding: OnboardingWindowController?
    private var timeoutContext: [String: Any] = [:]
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
        let monitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseUp, .keyDown]) { [weak self] event in
            guard let self, let index = self.inputs.lastIndex(where: { record in
                guard record["window"] as? Int == event.windowNumber else { return false }
                if event.type == .keyDown {
                    guard let time = record["timestamp"] as? Double else { return false }
                    return record["key_code"] as? UInt16 == event.keyCode && abs(time - event.timestamp) < 0.000001
                }
                return record["event_number"] as? Int == event.eventNumber
            }) else { return event }
            let observed = event.type == .keyDown ? "key_observed" : (event.type == .leftMouseDown ? "down_observed" : "up_observed")
            self.inputs[index][observed] = true
            self.inputs[index]["observed_responder"] = event.window?.firstResponder.map { NSStringFromClass(type(of: $0)) }
            self.trace("input observed \(self.inputs[index])")
            return event
        }
        defer { if let monitor { NSEvent.removeMonitor(monitor) } }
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
                try await wait("survivor profile shown after restart") { host.profileDirectory() == survivor }
                try record("relaunch_profile", true)
                if source == .removed {
                    let next = "Profile 3"
                    try edit { try $0.registerRegularProfiles(directories: [next]) }
                    let name = try require(snapshot.profiles.first { $0.directory == next }?.name, "next profile name")
                    try await confirm(next)
                    try await outcome(.deleted(next, name))
                    try record("next_profile_deleted", deletion.pending == nil && snapshot.profiles.map(\.directory) == [survivor])
                }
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
            result.merge(timeoutContext) { earlier, _ in earlier }
            result["error"] = error
            result["snapshot"] = diagnosticSnapshot()
            let name = [fixture.scenario.rawValue, resumedFrom].compactMap { $0 }.joined(separator: "-")
            if let path = runtime.promptScreenScreenshot(NSApp.keyWindow ?? host.window(), name: "profiledelete-\(name)-timeout") {
                result["screenshot"] = path
            }
        }
        onboarding?.close()
        server.stop()
        runtime.finishBrowserCheck(ok: error == nil, values: result)
    }

    private func exercise(_ workspace: WorkspaceAdapter) async throws {
        let spaceID = try require(snapshot.spaces.first?.id, "initial space")
        let spaceTitle = "Profile deletion source Space"
        let renamed = try await boundedReply("rename source Space") { workspace.renameSpace(id: spaceID, name: spaceTitle, completion: $0) }.get()
        runtime.showWorkspaceEdit(renamed)
        let originalSpace = try require(renamed.spaces.first { $0.id == spaceID }, "renamed initial space")
        try await settingsPane("profiles")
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
        let targetName = try require(snapshot.profiles.first { $0.directory == target }?.name, "target profile name")
        let expectedTitles = [targetName, "\(label) (\(survivor))", "\(label) (\(uncreated))"]
        try await wait("three profile cards") {
            probe?.profiles.count == 3 && [target, survivor, uncreated].map { probe?.renderedProfileLabel($0) } == expectedTitles
        }
        try await wait("space refusal") {
            let reason = probe?.profileMarker("profile-delete-spaces-" + target)
            return probe?.profileDeleteEnabled(target) == false && reason?.frame.isEmpty == false
                && reason?.text?.contains(originalSpace.title) == true
        }
        try record("spaces_refused", refuses(target))
        try record("duplicate_profile_cards", true)
        try await settingsPane("extensions")
        try await checkExtensionMenu("before deletion", directories: [target, survivor, uncreated], titles: expectedTitles)
        try record("extensions_include_uncreated", !profileExists(uncreated))

        try await settingsPane("profiles")
        try await clickMarker("profile-new-space-" + target)
        let createSheet = try await sheet("new Space sheet")
        let field = try await clickMarker("profile-space-name", in: createSheet, type: NSTextField.self)
        try await Self.enterText(survivorSpaceName, field: field, in: createSheet, label: "Space name", send: key) { name, ready in
            try await self.wait(name) { ready() }
        }
        try await clickMarker("profile-create-space", in: createSheet)
        try await wait("survivor Space created without switching") {
            snapshot.spaces.contains { $0.title == survivorSpaceName && $0.profileName == survivor }
                && snapshot.shownSpaceId == originalSpace.id && window?.attachedSheet == nil
                && probe?.profileMarker("profile-delete-spaces-" + survivor)?.text?.contains(survivorSpaceName) == true
        }
        let keep = try require(snapshot.spaces.first { $0.profileName == survivor }, "survivor Space").id
        try record("space_created_in_survivor", true)
        try await clickMarker("profile-manage-spaces-" + target)
        try await wait("Manage Spaces opened") {
            probe?.pageID == "spaces" && probe?.profileMarker(SettingsModel.spaceIconMarker(keep))?.frame.isEmpty == false
        }

        try edit { store in
            for (directory, title) in [(target, "Target archive"), (survivor, "Survivor archive")] {
                _ = try store.archiveLittleWindow(windowId: runtime.windowID, profile: directory,
                                                  url: website + directory.replacingOccurrences(of: " ", with: "-"), title: title)
            }
        }
        let targetArchive = try require(snapshot.archive.first { $0.title == "Target archive" }, "target Archive entry")
        runtime.switchWorkspaceSpace(keep)
        try await wait("survivor space selected") { runtime.snapshot.shownSpaceId == keep }
        let survivorArchive = try require(snapshot.archive.first { $0.title == "Survivor archive" }, "surviving Archive entry")
        try fixture.recordArchive([targetArchive, survivorArchive])
        let edited = try await boundedReply("delete source Space") { workspace.deleteSpace(id: originalSpace.id, completion: $0) }.get()
        runtime.showWorkspaceEdit(edited)
        try await wait("Default has no spaces") { snapshot.spaces.map(\.id) == [keep] }
        try seedRules()

        try await confirm(uncreated, cancelWithReturn: true)
        try await wait("Cancel keeps the uncreated profile card") {
            snapshot.profiles.contains { $0.directory == uncreated } && deletion.state == .idle
                && probe?.renderedProfileLabel(uncreated) == expectedTitles[2] && probe?.profileDeleteEnabled(uncreated) == true
        }
        try record("return_cancels", true)
        if fixture.scenario == .live {
            let folder = fixture.profile.appendingPathComponent(uncreated)
            try files.createDirectory(at: folder.appendingPathComponent("Ararat Tab History"), withIntermediateDirectories: true)
            try Data(String(repeating: "a", count: 32).utf8).write(to: folder.appendingPathComponent("Ararat Tab History Generation"))
            try record("history_without_registration", !deletion.engine.regularDirectories().contains(uncreated))
        }
        try await confirm(uncreated)
        try await outcome(.deleted(uncreated, label))
        try record("uncreated_deleted", !snapshot.profiles.contains { $0.directory == uncreated })
        window?.close()
        host.window().makeKeyAndOrderFront(nil)

        try await openSurvivorPage(url: "data:text/html;base64," + Data("<title>\(survivorTitle)</title>".utf8).base64EncodedString(), title: survivorTitle)
        let survivorTab = try require(tabs(host).first { $0.title == survivorTitle }, "survivor tab")
        let survivorItem = try require(survivorTab.itemId, "survivor split item")
        runtime.addSplitView(survivorItem)
        try await wait("survivor split ready") {
            guard let layout = try store({ $0.splitLayout(itemId: survivorItem) }), layout.children.count == 2 else { return false }
            let loaded = Set(tabs(host).filter { !$0.isLoading }.compactMap(\.itemId))
            observations["split_children"] = layout.children.map(\.id)
            return layout.children.allSatisfy { loaded.contains($0.id) }
        }
        let split = try store { $0.splitLayout(itemId: survivorItem) }
        try await openLittle()
        let targetTab = try await openTargetTab()
        let state = host.checkProfileState()
        try record("mixed_window_seeded", Self.profileContains(target, live: targetTab.liveId, in: state)
            && Self.profileContains(survivor, live: survivorTab.liveId, in: state) && targetTab.liveId != survivorTab.liveId)

        if fixture.scenario == .live {
            try await exerciseLive(targetTab: targetTab)
            try record("split_preserved_on_refusal", try store { $0.splitLayout(itemId: survivorItem) } == split)
        }
        let stalePasswords = try require(runtime.passwordsHandle(profile: target), "target password store")
        try await wait("target password store ready") { try await passwordRows(stalePasswords) != nil }
        try await confirm(target, rules: 4)
        if fixture.scenario == .live {
            try await wait("download holds deletion again") {
                deletion.state == .running(target, .downloads) && probe?.profileMarker("profile-delete-cancel-" + target)?.enabled == true
            }
            server.finishProfileDeleteDownload()
            try await wait("beforeunload after download") { deletion.state == .running(target, .beforeUnload) }
            try await answerBeforeUnload(stay: false)
        }
        try await outcome(.deleted(target, targetName))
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
        let staleState = try await boundedReply("stale target password callback") { done in
            stalePasswords.snapshot { state, _ in done(state) }
        }
        try record("stale_passwords_invalidated", staleState == .failed && absent())
        try await verifyNoRecreation()
        try await verifySurvivor()
    }

    private func exerciseLive(targetTab: any ARTabAPI) async throws {
        let targetPopup = try require(runtime.popups.first { $0.littleWindow?.profileName == target }?.host, "target Little Window host")
        targetPopup.window().makeKeyAndOrderFront(nil)
        try await wait("target Little Window ready") { targetPopup.window().isKeyWindow && targetPopup.profileDirectory() == target }
        targetPopup.checkCreateIncognito()
        try await wait("target private host created") { targetPrivate != nil }
        targetPrivate?.makeKeyAndOrderFront(nil)
        try await wait("target private window ready") { targetPrivate?.isVisible == true }
        try record("target_windows_seeded", targetLittle?.isVisible == true && targetPrivate?.isVisible == true)

        let prior = (runtime.snapshot.shownSpaceId, runtime.snapshot.selectedId)
        targetTab.prepareCheckBeforeUnload()
        try await wait("beforeunload fixture armed") { targetTab.checkHasBeforeUnload() }
        try await confirm(target, rules: 4)
        try await wait("beforeunload awaiting answer") { deletion.state == .running(target, .beforeUnload) }
        try await answerBeforeUnload(stay: true)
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
        let download = "/profiledelete-download"
        let source = try fixtureURL("/profiledelete-little")
        let href = try fixtureURL(download)
        let offset = server.profileDeleteRequests().count
        let inputOffset = server.peekRouteRequests().count
        targetPopup.window().makeKeyAndOrderFront(nil)
        try await wait("click target download link") {
            guard let tab = tabs(targetPopup).first(where: { $0.url == source && !$0.isLoading }),
                  let view = tab.view, view.window === targetPopup.window(), !view.visibleRect.isEmpty else { return false }
            let center = NSPoint(x: view.visibleRect.midX, y: view.visibleRect.midY)
            return click("download", point: view.convert(center, to: nil), in: targetPopup.window(), control: view)
        }
        try await wait("download received trusted click") {
            server.peekRouteRequests().dropFirst(inputOffset).contains {
                PeekCheck.matchesInput($0, source: source, target: "download", event: "click", flags: [], href: href)
            }
        }
        try await wait("target download active") {
            server.profileDeleteRequests().dropFirst(offset).contains(download) && targetPopup.checkInProgressDownloadCount() == 1
        }
        try await confirm(target, rules: 4)
        try await wait("downloads banner with Cancel") {
            deletion.state == .running(target, .downloads) && probe?.profileDeletionState == .running(target, .downloads, canCancel: true)
                && probe?.profileMarker("profile-delete-cancel-" + target)?.frame.isEmpty == false
        }
        try record("download_held", deletion.pending == nil && targetPopup.checkInProgressDownloadCount() == 1)
        try await clickMarker("profile-delete-cancel-" + target)
        try await outcome(.cancelled(target))
        try record("download_wait_cancelled", targetPopup.checkInProgressDownloadCount() == 1 && runtime.isRegisteredProfile(target))
    }

    private func checkExtensionMenu(_ stage: String, directories: [String], titles: [String]) async throws {
        let id = SettingsModel.extensionsProfileMenuMarker
        try await wait("Extensions selector ready " + stage) {
            probe?.extensionProfiles.sorted() == directories.sorted() && probe?.profileControlPoint(id) != nil
        }
        let probe = try require(probe, "Extensions probe")
        let document = try require(probe.detailScrollView?.documentView, "Extensions detail document")
        try record("extension_menu_post_access", CheckWindowWait.canPostHID())
        let targetWindow = try require(window, "Extensions window")
        let selection = probe.extensionProfile
        mouseEventNumber += 1
        var observedTitles: [String]?
        try await Self.readTrackingMenu(click: {
            guard probe.pressMarker(id, within: document, eventNumber: mouseEventNumber, trace: { hit in
                observations["extension_menu_hit_" + stage] = hit
                trace("Extensions selector \(stage) hit \(hit)")
            }) else { throw ProfileDeleteFixture.Failure("Extensions selector hit " + stage) }
            inputs.append(["target": id, "source": "HID mouse", "event_number": mouseEventNumber,
                           "window": targetWindow.windowNumber, "down_observed": false, "up_observed": false])
        }, observed: { items in
            observedTitles = items
            self.observations["extension_menu_items_" + stage] = items
            self.trace("Extensions menu \(stage) items \(items)")
        }, waitForEnd: { ended in
            try await self.wait("Extensions menu tracking ended " + stage) { ended() }
        })
        try record("Extensions menu " + stage, observedTitles?.sorted() == titles.sorted() && probe.extensionProfile == selection)
    }

    static func readTrackingMenu(click: () throws -> Void, observed: @escaping ([String]) -> Void,
                                 waitForEnd: (() -> Bool) async throws -> Void) async throws {
        let center = NotificationCenter.default
        var tracking: ObjectIdentifier?
        var ended = false
        let begin = center.addObserver(forName: NSMenu.didBeginTrackingNotification, object: nil, queue: nil) { notification in
            MainActor.assumeIsolated {
                guard tracking == nil, let menu = notification.object as? NSMenu else { return }
                tracking = ObjectIdentifier(menu)
                observed(menu.items.filter { !$0.isSeparatorItem && !$0.isHidden }.map(\.title))
                RunLoop.main.perform(inModes: [.eventTracking]) { MainActor.assumeIsolated { menu.cancelTracking() } }
            }
        }
        let end = center.addObserver(forName: NSMenu.didEndTrackingNotification, object: nil, queue: nil) { notification in
            MainActor.assumeIsolated {
                if let menu = notification.object as? NSMenu, ObjectIdentifier(menu) == tracking { ended = true }
            }
        }
        defer { center.removeObserver(begin); center.removeObserver(end) }
        try click()
        try await waitForEnd { ended }
    }

    private func verifyDeletion() async throws {
        try await wait("Default unregistered and disk directory removed", timeout: 38) {
            if case .failed(_, let reason) = deletion.state { throw ProfileDeleteFixture.Failure(reason) }
            return deletion.pending == nil && !profileExists(target)
                && chromiumDirectories()?.contains(survivor) == true
                && chromiumDirectories()?.contains(target) == false
                && snapshot.profiles.map(\.directory) == [survivor]
        }
        try record("default_deleted", absent())
        let routing = try store { $0.routing() }
        try record("routes_cleaned", routing.rules.map(\.id) == ["unrelated"]
            && routing.default == .littleWindow(.named(survivor)))
        try record("archive_preserved", fixture.preservesArchive(snapshot.archive))
        try await settingsPane("profiles")
        try await wait("Profiles removes both deleted IDs") {
            probe?.profiles.map(\.directory) == [survivor] && probe?.profileDeleteEnabled(survivor) == false
                && probe?.profileMarker("profile-delete-" + target) == nil && probe?.profileMarker("profile-delete-" + uncreated) == nil
        }
        try await settingsPane("extensions")
        try await checkExtensionMenu("after deletion", directories: [survivor], titles: [label])
        try record("settings_lists_cleaned", true)
        window?.close()
    }

    private func verifyNoRecreation() async throws {
        let staleEngine = try require(staleSearchEngine, "stale search engine ID")
        let search = EngineSearchEngineSettingsHost.shared
        let staleAccepted = try await boundedReply("stale search choice") {
            search.setDefaultSearchEngine(profile: target, id: staleEngine, completion: $0)
        }
        try record("stale_search_blocked", staleAccepted == false && absent())
        let query = "profiledelete fixture"
        let searchPort = try require(port, "fixture server port")
        try await wait("survivor search fixture installed") {
            host.profileDirectory() == survivor && host.checkUseSearchSuggestionFixture(searchPort)
        }
        let browser = host.window()
        browser.makeKeyAndOrderFront(nil)
        try await wait("survivor browser focused") { browser.isKeyWindow }
        try key("t", code: 17, in: browser, flags: .command)
        try await wait("search command bar ready") {
            guard let bar = runtime.commandPresenter, let editor = bar.view.field.currentEditor() else { return false }
            return bar.controller.isOpen && bar.panel.isKeyWindow && bar.panel.firstResponder === editor
        }
        let bar = try require(runtime.commandPresenter, "search command bar")
        try await Self.enterText(query, field: bar.view.field, in: bar.panel, label: "search query", send: key) { name, ready in
            try await self.wait(name) { ready() }
        }
        try await wait("search command ready") {
            let command = bar.controller
            let selectedTitle = bar.view.renderedSelectedTitle
            observations["rendered_search_selection"] = selectedTitle as Any? ?? NSNull()
            return selectedTitle == query && command.query == query && command.result.rows.indices.contains(command.selectedIndex)
                && command.result.rows[command.selectedIndex].target == .searchTerms(terms: query)
        }
        try key("\r", code: 36, in: bar.panel)
        try await wait("search reached loopback") { server.suggestRequests().searches.contains(query) }
        try record("survivor_search_no_recreation", absent())

        let path = "/profiledelete-cookie-read?external"
        let external = try fixtureURL(path)
        let offset = server.profileDeleteRequests().count
        let open = Process()
        open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        open.arguments = ["-a", Bundle.main.bundlePath, external]
        trace("Launch Services open path=\(path) bundle=\(Bundle.main.bundlePath)")
        try open.run()
        try await wait("Launch Services accepted external URL") { !open.isRunning }
        try record("external_open_accepted", open.terminationReason == .exit && open.terminationStatus == 0)
        try await wait("external link routed to survivor") {
            server.profileDeleteRequests().dropFirst(offset).contains(path) && runtime.externalURLs.isEmpty
                && !runtime.openingExternalURL && runtime.popups.contains {
                $0.littleWindow?.profileName == survivor && tabs($0.host).contains { $0.url == external && !$0.isLoading && $0.title == cookieTitle }
            }
        }
        try record("external_link_no_recreation", absent())
        let externalPopup = try require(runtime.popups.first { $0.littleWindow?.profileName == survivor
            && tabs($0.host).contains { $0.url == external } }, "external Little Window")
        externalPopup.littleWindow?.close(archive: false)
        try await wait("external Little Window closed") { !runtime.popups.contains { $0 === externalPopup } }

        let arc = fixture.root.appendingPathComponent("arc")
        try ArcFaviconCheck.writeDatabase(arc, profile: target, pages: [website])
        try ArcDataImportCheck.writeHistoryFixture(arc.appendingPathComponent("User Data/Default"))
        try ProfileDeleteFixture.arcSidebar.write(to: arc.appendingPathComponent("StorableSidebar.json"), atomically: true, encoding: .utf8)
        let model = try require(runtime.arcImportModel(directory: arc, detector: OnboardingFixtures.FixtureSourceDetector()), "data-only importer")
        let controller = OnboardingWindowController(model: model)
        onboarding = controller
        controller.open()
        let importWindow = try require(controller.window, "import window")
        func click(_ id: String) async throws {
            try await clickButton(id, in: importWindow) { $0.identifier?.rawValue == id }
        }
        let rendered = try require(controller.checkProbe(), "rendered import window")
        try await wait("data-only choices ready") {
            model.stage == .whatToImport && model.canImport && rendered.frame("onboarding-space-deleted-arc-space")?.isEmpty == false
                && Set(rendered.importChoices) == Set(OnboardingImportChoice.allCases.map(\.rawValue))
        }
        try record("data_import_choices_opened", true)
        for choice in [OnboardingImportChoice.workspace, .passwords] where model.importChoices.contains(choice) {
            try await click("onboarding-choice-" + choice.rawValue)
            try await wait("unchecked " + choice.rawValue) {
                !model.importChoices.contains(choice) && buttons(in: importWindow).contains {
                    $0.identifier?.rawValue == "onboarding-choice-" + choice.rawValue && $0.state == .off
                }
            }
        }
        try await wait("history alone selected") { model.importChoices == [.history] }
        try await click("onboarding-next")
        try await wait("data-only import prepared") { model.stage == .defaultBrowser && rendered.frame("onboarding-not-now")?.isEmpty == false }
        try await click("onboarding-not-now")
        try await wait("data-only import finished") {
            model.stage == .done && rendered.frame("onboarding-line-profile-skipped-" + target)?.isEmpty == false
        }
        try record("data_only_submitted", model.importChoices == [.history])
        try record("data_only_no_recreation", model.lines.contains { $0.id == "profile-skipped-" + target } && absent())
        controller.close()
        onboarding = nil
    }

    private var staleSearchEngine: String?

    private func seedSurvivorSecrets() async throws {
        let engines = try await boundedReply("target search candidates") { done in
            EngineSearchEngineSettingsHost.shared.searchEngines(profile: target, completion: done)
        }
        staleSearchEngine = try require(engines.first(where: { !$0.selected })?.id, "target search choice")
        let passwords = try require(runtime.passwordsHandle(profile: survivor), "survivor password store")
        try await wait("password store ready") { try await passwordRows(passwords) != nil }
        let buffer = Array(storedPassword.utf16)
        try record("password_fixture_written", buffer.withUnsafeBufferPointer {
            passwords.addWebsite(website, username: username, password: $0.baseAddress!, length: UInt($0.count))
        })
        let path = fixture.root.appendingPathComponent("extension")
        try files.createDirectory(at: path, withIntermediateDirectories: false)
        let manifest = #"{"name":"Profile deletion fixture extension","version":"1.0","manifest_version":3,"action":{"default_title":"Fixture"}}"#
        try manifest.write(to: path.appendingPathComponent("manifest.json"), atomically: true, encoding: .utf8)
        let status = try await boundedReply("unpacked extension load") {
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
        try await wait("saved download completed") { (try? Data(contentsOf: saved)) == Data(repeating: 65, count: 8192) }
        try record("saved_file_preserved", true)
    }

    private func verifySecrets() async throws {
        let passwords = try require(runtime.passwordsHandle(profile: survivor), "survivor password store")
        var row: (any ARPasswordRowAPI)?
        try await wait("survivor password still present") {
            row = try await passwordRows(passwords)?.first { $0.username == username && $0.website == website }
            return row != nil
        }
        let rowID = try require(row?.rowID, "survivor password row")
        let matches = try await boundedReply("survivor fixture password bytes") { done in
            passwords.revealRow(rowID) { buffer, length in
                done(buffer.map { UnsafeBufferPointer(start: $0, count: Int(length)).elementsEqual(self.storedPassword.utf16) } ?? false)
            }
        }
        try record("survivor_password_preserved", matches == true)
        try await wait("survivor extension still enabled") {
            let row = EngineExtensionSettingsHost.shared.extensions(profile: survivor).rows.first { $0.name == extensionName }
            observations["fixture_extension_enabled"] = row?.enabled as Any? ?? NSNull()
            return row?.enabled == true
        }
        try record("survivor_extension_preserved", true)
    }

    private func passwordRows(_ handle: any ARPasswordsAPI) async throws -> [any ARPasswordRowAPI]? {
        try await boundedReply("read password store") { done in
            handle.snapshot { state, rows in
                self.observations["password_store_state"] = String(describing: state)
                self.observations["password_row_count"] = rows.count
                done(state == .ready ? rows : nil)
            }
        }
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
        try await settingsPane("profiles")
        try await wait("ready delete control \(directory)") {
            window?.isKeyWindow == true && probe?.profileDeleteEnabled(directory) == true
        }
        try await clickMarker("profile-delete-" + directory)
        let alert = try await sheet("delete confirmation \(directory)")
        try await wait("default Cancel ready " + directory) {
            alert.isKeyWindow && alert.defaultButtonCell?.title == "Cancel" && alert.defaultButtonCell?.isEnabled == true
                && buttons(in: alert).contains { $0.title == "Delete Profile" && $0.isEnabled && !$0.isHiddenOrHasHiddenAncestor }
        }
        let text = alert.contentView.map(textValues) ?? []
        let profile = try require(snapshot.profiles.first { $0.directory == directory }, "confirmation profile")
        try record("confirmation_" + directory, text.contains("Delete profile ‘\(profile.name)’ from this Mac?")
            && text.contains { $0.contains("Air Traffic Control: \(rules)") && $0.contains("Saved files stay")
                && $0.contains("Archived tabs move to a remaining profile’s Archive.")
                && (directory != uncreated || $0.components(separatedBy: .newlines).contains("Profile directory: " + directory)) }
            && alert.defaultButtonCell?.title == "Cancel")
        if cancelWithReturn {
            try key("\r", code: 36, in: alert)
        } else {
            try await clickButton("Delete Profile " + directory, in: alert) { $0.title == "Delete Profile" }
        }
        try await wait("confirmation dismissed " + directory) { alert.isVisible == false && window?.attachedSheet !== alert }
    }

    private func textValues(_ view: NSView) -> [String] {
        (view as? NSTextField).map { [$0.stringValue] } ?? view.subviews.flatMap(textValues)
    }

    private func settingsPane(_ pane: String) async throws {
        if window?.isKeyWindow != true {
            let browser = host.window()
            browser.makeKeyAndOrderFront(nil)
            try await wait("browser ready for Settings") { browser.isKeyWindow }
            try key(",", code: 43, in: browser, flags: .command)
        }
        try await wait("Settings window ready") { window?.isKeyWindow == true && window?.attachedSheet == nil }
        if probe?.pageID != pane {
            let id = SettingsModel.railTitleMarker(pane)
            try await wait("click " + id) {
                guard let window, let probe, let point = probe.profileControlPoint(id),
                      let document = probe.railDocumentView(for: id) else { return false }
                return click(id, point: point, in: window, control: document)
            }
            try await wait("Settings pane " + pane) { probe?.pageID == pane }
        }
    }

    @discardableResult
    private func clickMarker<T: NSControl>(_ id: String, in sheet: NSWindow? = nil, type: T.Type = NSButton.self) async throws -> T {
        var control: T?
        try await wait("click " + id) {
            guard let target = sheet ?? window, let point = probe?.profileControlPoint(id, in: sheet),
                  let marker = probe?.profileMarker(id, in: sheet), let root = target.contentView else { return false }
            let actual = root.hitTest(root.superview?.convert(point, from: nil) ?? point)
            observations["marker_hit"] = ["id": id, "point": [point.x, point.y],
                                           "hit": actual.map { NSStringFromClass(Swift.type(of: $0)) } ?? "none"]
            guard let hit = Self.hitControl(type, at: point, markerSize: marker.frame.size, in: root) else { return false }
            control = hit
            return click(id, point: point, in: target, control: hit)
        }
        return try require(control, id)
    }

    static func hitControl<T: NSControl>(_ type: T.Type, at point: NSPoint, markerSize: NSSize, in root: NSView) -> T? {
        let marker = NSRect(x: point.x - markerSize.width / 2, y: point.y - markerSize.height / 2,
                            width: markerSize.width, height: markerSize.height)
        var view = root.hitTest(root.superview?.convert(point, from: nil) ?? point)
        while let current = view {
            if let control = current as? T {
                let center = control.convert(NSPoint(x: control.bounds.midX, y: control.bounds.midY), to: nil)
                return control.isEnabled && marker.contains(center) ? control : nil
            }
            view = current.superview
        }
        return nil
    }

    private func buttons(in window: NSWindow) -> [NSButton] {
        func buttons(_ view: NSView) -> [NSButton] {
            (view as? NSButton).map { [$0] } ?? view.subviews.flatMap(buttons)
        }
        return window.contentView.map(buttons) ?? []
    }

    private func clickButton(_ label: String, in window: NSWindow, matching: (NSButton) -> Bool) async throws {
        try await wait("click " + label) {
            guard let button = buttons(in: window).first(where: { matching($0) && $0.isEnabled && !$0.isHiddenOrHasHiddenAncestor }) else { return false }
            let rect = Self.buttonClickRect(button)
            guard !rect.isEmpty else { return false }
            let center = NSPoint(x: rect.midX, y: rect.midY)
            return button.visibleRect.contains(center) && click(label, point: button.convert(center, to: nil), in: window, control: button)
        }
    }

    static func buttonClickRect(_ button: NSButton) -> NSRect {
        if button.identifier?.rawValue.hasPrefix("onboarding-choice-") == true {
            return button.cell?.imageRect(forBounds: button.bounds) ?? .zero
        }
        return button.bounds
    }

    private func click(_ label: String, point: NSPoint, in window: NSWindow, control: NSView) -> Bool {
        guard window.isVisible, window.isKeyWindow, let root = window.contentView,
              let hit = root.hitTest(root.superview?.convert(point, from: nil) ?? point) else { return false }
        let timestamp = ProcessInfo.processInfo.systemUptime
        mouseEventNumber += 1
        observations["hit_test"] = ["target": label, "point": [point.x, point.y], "hit": NSStringFromClass(type(of: hit)),
                                    "control": NSStringFromClass(type(of: control))]
        guard hit === control || hit.isDescendant(of: control) else { return false }
        if label.hasPrefix("onboarding-choice-") {
            let screenPoint = window.convertPoint(toScreen: point)
            guard NSWindow.windowNumber(at: screenPoint, belowWindowWithWindowNumber: 0) == window.windowNumber,
                  let top = NSScreen.screens.first?.frame.maxY, CheckWindowWait.canPostHID() else { return false }
            let location = CGPoint(x: screenPoint.x, y: top - screenPoint.y)
            guard SettingsCheckProbe.postMouseClick(at: location, eventNumber: mouseEventNumber) else { return false }
            inputs.append(["target": label, "source": "HID mouse", "event_number": mouseEventNumber, "window": window.windowNumber,
                           "point": [point.x, point.y], "down_observed": false, "up_observed": false])
            trace("input \(inputs[inputs.count - 1])")
            return true
        }
        let tracksButton = control is NSButton
        inputs.append(["target": label, "source": "AppKit mouse", "delivery": tracksButton ? "window tracking" : "queued", "window": window.windowNumber, "timestamp": timestamp,
                     "point": [point.x, point.y], "hit": NSStringFromClass(type(of: hit)), "event_number": mouseEventNumber,
                     "down_observed": false, "up_observed": false])
        trace("input \(inputs[inputs.count - 1])")
        return SettingsCheckProbe.clickWindowPoint(point, delivery: tracksButton ? .tracking : .queued, in: window,
                                                   timestamp: timestamp, eventNumber: mouseEventNumber)
    }

    static func enterText(_ text: String, field: NSTextField, in window: NSWindow, label: String,
                          send: (String, UInt16, NSWindow, NSEvent.ModifierFlags) throws -> Void,
                          wait: (String, () -> Bool) async throws -> Void) async throws {
        var prefix = ""
        for character in text {
            try await wait("\(label) focused before character \(prefix.count + 1)") {
                guard let editor = field.currentEditor() else { return false }
                return window.isKeyWindow && field.window === window && window.firstResponder === editor && editor.string == prefix
            }
            guard let code = fixtureKeyCodes[character.lowercased()] else {
                throw ProfileDeleteFixture.Failure("Unsupported fixture character: \(character)")
            }
            try send(String(character), code, window, character.isUppercase ? .shift : [])
            prefix.append(character)
            try await wait("\(label) rendered character \(prefix.count)") {
                field.currentEditor()?.string == prefix && field.stringValue == prefix
            }
        }
    }

    private static let fixtureKeyCodes: [String: UInt16] = [
        "a": 0, "s": 1, "d": 2, "f": 3, "x": 7, "c": 8, "v": 9, "e": 14, "r": 15,
        "t": 17, "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, " ": 49
    ]

    private func key(_ characters: String, code: UInt16, in window: NSWindow, flags: NSEvent.ModifierFlags = []) throws {
        let timestamp = ProcessInfo.processInfo.systemUptime
        guard window.isVisible, window.isKeyWindow, let responder = window.firstResponder,
              let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: timestamp,
                windowNumber: window.windowNumber, context: nil, characters: characters, charactersIgnoringModifiers: characters,
                isARepeat: false, keyCode: code) else { throw ProfileDeleteFixture.Failure("Key target unavailable: \(code)") }
        inputs.append(["target": NSStringFromClass(type(of: responder)), "source": "AppKit key", "window": window.windowNumber,
                     "timestamp": event.timestamp, "key_code": code, "characters": characters, "modifiers": flags.rawValue, "key_observed": false])
        trace("input \(inputs[inputs.count - 1])")
        NSApp.postEvent(event, atStart: false)
    }

    private func answerBeforeUnload(stay: Bool) async throws {
        var alert: NSWindow?
        try await wait("target beforeunload dialog ready") {
            guard deletion.state == .running(target, .beforeUnload), let key = NSApp.keyWindow,
                  key !== window, key !== host.window(), key.isVisible else { return false }
            let choices = buttons(in: key).filter { $0.isEnabled && !$0.isHiddenOrHasHiddenAncestor }
            guard choices.contains(where: { $0.title == "Leave" }),
                  choices.contains(where: { $0.title == "Cancel" && $0.keyEquivalent == "\u{1b}" }) else { return false }
            alert = key
            return true
        }
        try await clickButton(stay ? "Stay on Page" : "Leave Page", in: require(alert, "beforeunload dialog")) {
            stay ? ($0.title == "Cancel" && $0.keyEquivalent == "\u{1b}") : $0.title == "Leave"
        }
        try await wait(stay ? "Stay dismissed beforeunload" : "Leave dismissed beforeunload") { alert?.isVisible == false }
    }

    private func sheet(_ name: String) async throws -> NSWindow {
        try await wait(name) { window?.attachedSheet?.isVisible == true && window?.attachedSheet?.isKeyWindow == true }
        return try require(window?.attachedSheet, name)
    }

    private func outcome(_ expected: ProfileDeletion.State) async throws {
        try await wait("deletion outcome \(expected)", timeout: 38) {
            switch deletion.state {
            case .failed(_, let reason), .blocked(_, let reason): throw ProfileDeleteFixture.Failure(reason)
            default: break
            }
            guard deletion.state == expected else { return false }
            if case .deleted(let directory, _) = expected, profileExists(directory) {
                throw ProfileDeleteFixture.Failure("Profile deleted while its directory still exists")
            }
            switch expected {
            case .cancelled(let directory), .deleted(let directory, _):
                let marker = probe?.profileMarker("profile-deletion-status-" + directory)
                return marker?.frame.isEmpty == false && marker?.text == (expected == .cancelled(directory)
                    ? "Profile deletion was canceled. No profile data was deleted." : "Profile deleted.")
            default: return true
            }
        }
    }

    static func profileContains(_ directory: String, live: String, in state: [String: Any]) -> Bool {
        let browsers = state["browsers"] as? [[String: Any]] ?? []
        let browser = browsers.first { $0["profile"] as? String == directory && $0["off_the_record"] as? Bool == false }
        return (browser?["tabs"] as? [[String: Any]])?.contains { $0["id"] as? String == live } == true
    }

    private func openTargetTab() async throws -> any ARTabAPI {
        let path = "/profiledelete-target"
        let url = try fixtureURL(path)
        host.prepareTransferProfile(target)
        try await wait("target profile browser ready") { host.hasBrowser(forProfile: target) }
        let offset = server.profileDeleteRequests().count
        try record("target_browser_selected", host.setProfileDirectory(target))
        host.checkNavigate(url, disposition: "foreground")
        try record("survivor_browser_restored", host.setProfileDirectory(survivor))
        try await wait("Target ready request") { server.profileDeleteRequests().dropFirst(offset).contains(path) }
        var targetTab: (any ARTabAPI)?
        try await wait("Target ready loaded") {
            targetTab = tabs(host).first { $0.url == url && $0.title == targetTitle && !$0.isLoading
                && Self.profileContains(target, live: $0.liveId, in: host.checkProfileState()) }
            return targetTab != nil
        }
        let tab = try require(targetTab, "target tab")
        trace("target ready GET \(path) profile=\(target) live=\(tab.liveId) title=\(tab.title)")
        return tab
    }

    private func openLittle() async throws {
        let path = "/profiledelete-little"
        let url = try fixtureURL(path)
        runtime.openLittleWindow(url: url, profile: target)
        try await wait("target Little Window created") { targetLittle != nil }
        targetLittle?.makeKeyAndOrderFront(nil)
        try await wait("Target Little ready loaded") {
            server.profileDeleteRequests().contains(path) && runtime.popups.contains {
                $0.littleWindow?.profileName == target && tabs($0.host).contains { $0.url == url && $0.title == "Target Little ready" && !$0.isLoading }
            }
        }
    }

    private func openSurvivorPage(path: String, title: String) async throws {
        let offset = server.profileDeleteRequests().count
        try await openSurvivorPage(url: fixtureURL(path), title: title)
        try await wait("survivor GET " + path) { server.profileDeleteRequests().dropFirst(offset).contains(path) }
    }

    private func openSurvivorPage(url: String, title: String) async throws {
        let workspace = try require(runtime.workspace, "survivor workspace")
        let change = try await boundedReply("create survivor tab " + title) { workspace.createTab(url: url, completion: $0) }.get()
        let id = try require(change.id, "survivor tab id")
        runtime.showAndSelect(.success(change.snapshot), selectedItem: id)
        try await wait(title) {
            host.profileDirectory() == survivor && host.activeItemId() == id
                && tabs(host).contains { $0.itemId == id && $0.title == title && $0.url == url && !$0.isLoading }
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
        guard let registered = chromiumDirectories() else { return false }
        return [target, uncreated].allSatisfy { !registered.contains($0) && !profileExists($0) && !runtime.isRegisteredProfile($0) }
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
        let ids = ["profile-deletion-status-", "profile-delete-", "profile-delete-last-", "profile-delete-spaces-", "profile-new-space-",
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
        let key = NSApp.keyWindow
        let search = server.suggestRequests()
        let saved = fixture.root.appendingPathComponent("saved")
        let entries = try? files.contentsOfDirectory(at: saved, includingPropertiesForKeys: [.fileSizeKey])
        let savedFiles = entries?.sorted { $0.lastPathComponent < $1.lastPathComponent }.map { url -> [String: Any] in
            let size = try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize
            return ["name": url.lastPathComponent, "size": size as Any? ?? NSNull()]
        }
        return ["state": String(describing: deletion.state), "pending": String(describing: deletion.pending),
         "profiles": snapshot.profiles.map(\.directory), "chromium_profiles": chromiumDirectories()?.sorted() ?? [],
         "profile_directories_on_disk": [target, survivor, uncreated].filter(profileExists),
         "settings_profiles": settingsProbe?.profiles.map(\.directory) ?? [], "extension_profiles": settingsProbe?.extensionProfiles ?? [],
         "card_headings": [target, survivor, uncreated].map { settingsProbe?.renderedProfileLabel($0) as Any? ?? NSNull() },
         "space_titles": snapshot.spaces.map(\.title), "spaces": snapshot.spaces.map(\.profileName), "windows": NSApp.windows.filter(\.isVisible).map(\.title),
         "host": host.checkProfileState(), "settings": settingsProbe?.pageID ?? "", "markers": markers,
         "default_button": attachedSheet?.defaultButtonCell?.title ?? "", "import_title": onboarding?.checkProbe()?.title ?? "",
         "import_report": onboarding?.checkProbe()?.reportLines ?? [], "key_window": key?.title as Any? ?? NSNull(), "key_buttons": key.map { buttons(in: $0).map(\.title) } ?? [],
         "last_input": inputs.last ?? [:], "inputs": inputs, "observations": observations,
         "requests": server.profileDeleteRequests(), "page_events": server.peekRouteRequests(), "searches": search.searches,
         "command_bar": runtime.commandBarCheckDiagnostics(), "onboarding": onboarding?.checkProbe()?.stageName ?? "",
         "import_choices": onboarding?.model.importChoices.map(\.rawValue).sorted() ?? [],
         "import_lines": onboarding?.model.lines.map(\.id) ?? [],
         "popups": runtime.popups.compactMap { $0.host?.checkProfileState() },
         "target_downloads": runtime.popups.first { $0.littleWindow?.profileName == target }?.host?.checkInProgressDownloadCount() ?? 0,
         "private_visible": targetPrivate?.isVisible ?? false, "little_visible": targetLittle?.isVisible ?? false,
         "archive": snapshot.archive.map(\.title), "routes": (try? store { $0.routing().rules.map(\.id) }) ?? [],
         "shown_space": runtime.snapshot.shownSpaceId ?? "", "selected": runtime.snapshot.selectedId ?? "",
         "saved_files": savedFiles as Any? ?? NSNull(),
         "saved_file_size": (try? saved.appendingPathComponent("profiledelete.bin").resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0,
         "sheet_text": attachedSheet?.contentView.map(textValues) ?? [],
         "sheet_first_responder": attachedSheet?.firstResponder.map { NSStringFromClass(type(of: $0)) } as Any? ?? NSNull(),
         "tabs": tabs(host).map { ["live": $0.liveId, "item": $0.itemId ?? "", "title": $0.title, "url": $0.url, "loading": $0.isLoading] }]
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
        guard result else {
            step = name
            throw ProfileDeleteFixture.Failure(name)
        }
    }

    private func require<T>(_ value: T?, _ name: String) throws -> T {
        guard let value else {
            step = name
            throw ProfileDeleteFixture.Failure(name)
        }
        return value
    }

    private func wait(_ name: String, timeout: Int = 10, until ready: () async throws -> Bool) async throws {
        step = name
        trace("wait \(name)")
        let deadline = ContinuousClock.now + .seconds(timeout)
        while !(try await ready()) {
            if let serverError { throw ProfileDeleteFixture.Failure(serverError) }
            step = name
            guard ContinuousClock.now < deadline else {
                timeoutContext = CheckWindowWait.timeoutContext()
                throw ProfileDeleteFixture.Failure("timed out: \(name)")
            }
            try await Task.sleep(for: .milliseconds(50))
        }
        step = name
        trace("ready \(name)")
    }

    private func boundedReply<T>(_ name: String, _ start: (@escaping @MainActor @Sendable (T) -> Void) -> Void) async throws -> T {
        var value: T?
        start { value = $0 }
        try await wait(name) { value != nil }
        return try require(value, name)
    }
}
