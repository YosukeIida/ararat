import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

@MainActor
final class ProfileNamesCheck {
    static let mode = "profile-names"
    static let fixtureArgument = "--ararat-arc-fixture="
    private let names = ["Default": "Personal", "Profile 1": "日本語"]
    private let spaces = ["Default": "space-work", "Profile 1": "space-home"]
    private let unusedProfile = "Profile 2"
    private let unusedName = "No spaces"
    private var unusedProfileDirectory: URL?
    private var firstEngine: String?
    private var conditions: [String: Bool] = [:]
    private var urls: [String: String] = [:]
    private var originalEngines: [String: String] = [:]
    private var untouchedEngine: String?
    private var replacement: String?
    private var onboarding: OnboardingWindowController?
    private var submitted = false
    private var expectedURL: String?
    private var resolving = false
    private let query = "profile routing fixture"

    func tick(_ runtime: Runtime) {
        runtime.browserCheckAttempts += 1
        func finish(_ error: String? = nil) {
            var values: [String: Any] = ["conditions": conditions, "search_urls": urls,
                                         "phase": runtime.browserCheckPhase,
                                         "onboarding_stage": onboarding?.checkProbe()?.stageName ?? "",
                                         "shown_space": runtime.snapshot.shownSpaceId ?? "",
                                         "host_profile": runtime.host?.profileDirectory() ?? "",
                                         "expected_url": expectedURL ?? "",
                                         "submitted": submitted,
                                         "window_key": runtime.host?.window().isKeyWindow ?? false,
                                         "command_bar_open": runtime.commandPresenter?.controller.isOpen ?? false,
                                         "tab_urls": (runtime.host?.tabs() as? [any ARTabAPI])?.map(\.url) ?? []]
            if let error { values["error"] = error }
            runtime.finishBrowserCheck(ok: error == nil && conditions.values.allSatisfy { $0 }, values: values)
        }
        guard runtime.browserCheckAttempts < 300 else { finish("Timed out"); return }
        guard let host = runtime.host else { return }

        switch runtime.browserCheckPhase {
        case 0:
            let argument = Self.fixtureArgument
            let temporary = [NSTemporaryDirectory(), "/tmp"].map {
                URL(fileURLWithPath: $0, isDirectory: true).resolvingSymlinksInPath().path + "/"
            }
            guard let path = CommandLine.arguments.first(where: { $0.hasPrefix(argument) })
                    .map({ String($0.dropFirst(argument.count)) }),
                  let userData = CommandLine.arguments.first(where: { $0.hasPrefix("--user-data-dir=") })
                    .map({ URL(fileURLWithPath: String($0.dropFirst("--user-data-dir=".count))) })
                    .map({ $0.resolvingSymlinksInPath() }),
                  temporary.contains(where: { userData.path.hasPrefix($0) }),
                  temporary.contains(where: { URL(fileURLWithPath: path).resolvingSymlinksInPath().path.hasPrefix($0) }),
                  let model = runtime.arcImportModel(directory: URL(fileURLWithPath: path),
                                                     detector: OnboardingFixtures.FixtureSourceDetector()) else {
                finish("A scratch Arc fixture directory is required")
                return
            }
            unusedProfileDirectory = userData.appendingPathComponent(unusedProfile, isDirectory: true)
            let controller = OnboardingWindowController(model: model)
            onboarding = controller
            controller.open()
            controller.checkClick("onboarding-next")
            controller.checkClick("onboarding-next")
            runtime.browserCheckPhase = 1
        case 1:
            guard let probe = onboarding?.checkProbe(), probe.spaceRows.count == names.count else { return }
            conditions["onboarding_names"] = names.allSatisfy { directory, name in
                probe.spaceRows.contains { $0.id == "onboarding-space-\(spaces[directory] ?? "")" && $0.text.contains(name) }
            }
            probe.model.setImportChoice(.history, enabled: false)
            probe.model.setImportChoice(.passwords, enabled: false)
            probe.click("onboarding-next")
            runtime.browserCheckPhase = 2
        case 2:
            guard let probe = onboarding?.checkProbe(), probe.stage == .defaultBrowser else { return }
            probe.click("onboarding-not-now")
            runtime.browserCheckPhase = 3
        case 3:
            guard onboarding?.model.stage == .done,
                  Set(spaces.values).isSubset(of: runtime.snapshot.spaces.map(\.id)) else { return }
            onboarding?.close()
            runtime.switchWorkspaceSpace(spaces["Profile 1"]!)
            runtime.browserCheckPhase = 4
        case 4:
            guard runtime.snapshot.shownSpaceId == spaces["Profile 1"],
                  host.profileDirectory() == "Profile 1" else { return }
            guard let unusedProfileDirectory, !FileManager.default.fileExists(atPath: unusedProfileDirectory.path) else {
                finish("Expected an uncreated, space-less profile before opening Settings")
                return
            }
            runtime.openSettings()
            guard let probe = runtime.settings?.checkProbe() else { finish("Settings is unavailable"); return }
            probe.openProfilesPane()
            runtime.browserCheckPhase = 5
        case 5:
            guard let probe = runtime.settings?.checkProbe(),
                  let first = probe.searchEngines(profile: "Default"),
                  let second = probe.searchEngines(profile: "Profile 1"),
                  let unused = probe.searchEngines(profile: unusedProfile),
                  let unusedProfileDirectory else { return }
            guard let firstDefault = first.first(where: \.selected),
                  let secondDefault = second.first(where: \.selected),
                  let alternate = second.first(where: { !$0.selected && $0.name != firstDefault.name }) else {
                finish("No alternate default search engine")
                return
            }
            probe.layout()
            let settingsNames = names.merging([unusedProfile: unusedName]) { current, _ in current }
            conditions["settings_names"] = probe.profiles.count == settingsNames.count &&
                settingsNames.allSatisfy { directory, name in
                probe.profiles.contains { $0.directory == directory && $0.name == name }
                    && probe.marker(SettingsModel.rowMarker("profile-name-\(directory)")) != nil
            }
            conditions["listing_leaves_profile_uncreated"] =
                !FileManager.default.fileExists(atPath: unusedProfileDirectory.path) &&
                !runtime.snapshot.spaces.contains { $0.profileName == unusedProfile }
            conditions["uncreated_profile_has_no_selection"] = unused.allSatisfy { !$0.selected }
            guard conditions["listing_leaves_profile_uncreated"] == true,
                  conditions["uncreated_profile_has_no_selection"] == true,
                  let firstChoice = unused.first(where: { $0.name == alternate.name }) else {
                finish("Expected unselected choices for the space-less profile without creating it")
                return
            }
            firstEngine = firstChoice.id
            probe.setDefaultSearchEngine(profile: unusedProfile, id: firstChoice.id)
            originalEngines = ["Default": firstDefault.id, "Profile 1": secondDefault.id]
            replacement = alternate.id
            probe.setDefaultSearchEngine(profile: "Profile 1", id: alternate.id)
            EngineSearchEngineSettingsHost.shared.searchEngines(profile: "Default") { [weak self] rows in
                self?.untouchedEngine = rows.first(where: \.selected)?.id
            }
            runtime.browserCheckPhase = 6
        case 6:
            guard let probe = runtime.settings?.checkProbe(),
                  probe.searchEngines(profile: "Profile 1")?.first(where: \.selected)?.id == replacement,
                  let firstEngine, let unused = probe.searchEngines(profile: unusedProfile),
                  let unusedProfileDirectory, let untouchedEngine else { return }
            var isDirectory: ObjCBool = false
            conditions["first_pick_creates_and_selects"] =
                FileManager.default.fileExists(atPath: unusedProfileDirectory.path, isDirectory: &isDirectory)
                && isDirectory.boolValue && unused.first(where: \.selected)?.id == firstEngine
            conditions["only_target_selection_changed"] =
                untouchedEngine == originalEngines["Default"]
                    && replacement != originalEngines["Profile 1"]
            runtime.settings?.close()
            runtime.browserCheckPhase = 7
        case 7, 8:
            let directory = runtime.browserCheckPhase == 7 ? "Profile 1" : "Default"
            guard runtime.snapshot.shownSpaceId == spaces[directory], host.profileDirectory() == directory else { return }
            if expectedURL == nil && !resolving {
                resolving = true
                host.resolveSearchURL(query) { [weak self] url in
                    MainActor.assumeIsolated {
                        self?.expectedURL = url
                        self?.resolving = false
                    }
                }
            }
            guard let expectedURL else { return }
            if !submitted {
                if runtime.commandPresenter?.controller.isOpen != true {
                    NSApp.activate(ignoringOtherApps: true)
                    host.window().makeKeyAndOrderFront(nil)
                    guard host.window().isKeyWindow else { return }
                    runtime.keyboardSend(host, command: "new", key: "t", code: 17, flags: .command, screen: true)
                }
                guard let bar = runtime.commandPresenter?.controller, bar.isOpen, bar.mode == .newTab else { return }
                if bar.query != query { bar.update(query: query); return }
                guard bar.localRowCount > 0 else { return }
                bar.commit(forceNewTab: false)
                submitted = true
            }
            guard (host.tabs() as? [any ARTabAPI])?.contains(where: { $0.url == expectedURL }) == true else { return }
            urls[directory] = expectedURL
            conditions[directory == "Default" ? "untouched_profile_command_t" : "changed_profile_command_t"] = true
            if runtime.browserCheckPhase == 7 {
                self.expectedURL = nil
                submitted = false
                runtime.switchWorkspaceSpace(spaces["Default"]!)
                runtime.browserCheckPhase = 8
            } else {
                conditions["different_search_urls"] = urls["Default"] != urls["Profile 1"]
                finish()
            }
        default: break
        }
    }
}
