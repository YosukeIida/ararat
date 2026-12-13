import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

@MainActor
final class WebStoreCheck {
    static let fixture = "webstore-fixture"
    nonisolated static let live = "webstore-live"
    static let id = "aapbdbdomjkkjkaonfhkkikfgjllcleb"

    private enum Phase: String {
        case start, proof, privateWindow, page, prompt, policyPrompt, result, closed, installed
        case corrupt, settings, sourcePinned, otherProfile, pinned, idle, commit, update
        case otherProfileClosePrompt, otherProfileClosed, otherProfileCancelPrompt, otherProfileCancelled
        case otherProfileInstallPrompt, otherProfileInstalled
    }

    private let mode: String
    private let scenario: String
    private let pageURL: String
    private let deadline: Date
    private var phase = Phase.start
    private var lastReportedPhase: Phase?
    private var targetProfile: String?
    private var installChecks: [String: Bool] = [:]
    private var conditions: [String: Bool] = [:]
    private var fixtureTabID: String?
    private weak var privateRuntime: Runtime?
    private var requestedSeed = false
    private var requestedDuplicate = false
    private var postInstallDialog = ""
    private var policyDialog = ""
    private var settleUntil: TimeInterval = 0

    init(mode: String) {
        self.mode = mode
        let arguments = CommandLine.arguments
        scenario = arguments.first { $0.hasPrefix("--ararat-webstore-case=") }
            .map { String($0.dropFirst("--ararat-webstore-case=".count)) } ?? ""
        pageURL = mode == Self.live
            ? "https://chromewebstore.google.com/detail/google-translate/" + Self.id
            : arguments.first { $0.hasPrefix("--apps-gallery-url=") }
                .map { String($0.dropFirst("--apps-gallery-url=".count)) } ?? ""
        deadline = Date().addingTimeInterval(mode == Self.live ? 240 : 40)
    }

    static func hasPostInstallText(in window: NSWindow) -> Bool {
        guard let content = window.contentView else { return false }
        var elements: [Any] = [content]
        while let next = elements.popLast() {
            guard let element = next as? NSAccessibilityProtocol else { continue }
            let role = element.accessibilityRole()
            if role == .staticText, element.accessibilityValue() as? String == "Find it in Site controls." {
                return true
            }
            elements.append(contentsOf: element.accessibilityChildren() ?? [])
        }
        return false
    }

    func tick(_ runtime: Runtime) {
        if phase != lastReportedPhase {
            lastReportedPhase = phase
            trace("waiting")
        }
        guard Date() < deadline else {
            let failedChecks = installChecks.filter { !$0.value }
                .map { "\($0.key)=\($0.value)" }.sorted().joined(separator: ", ")
            let error = failedChecks.isEmpty ? "check timed out" : "check timed out: " + failedChecks
            finish(runtime, error: error)
            return
        }
        guard let host = runtime.host, host.hasBrowser() else { return }
        let tabHost = privateRuntime?.host ?? host
        let tabs = tabHost.tabs() as? [any ARTabAPI] ?? []
        let fixtureTab = tabs.first { $0.url == pageURL }
        let registry = host.checkWebStoreRegistry(Self.id)
        let installed = registry["installed"]?.boolValue
        let settingsOwner = runtime.root ?? runtime
        let settings = settingsOwner.settings

        switch phase {
        case .start:
            guard host.activeItemId() != nil else {
                if !requestedSeed,
                   let row = runtime.snapshot.spaces.first(where: { $0.id == runtime.snapshot.shownSpaceId })?.today.first {
                    requestedSeed = true
                    trace("select seed", ["item": row.id])
                    runtime.selectCheckSeed(row)
                }
                return
            }
            guard registry["automatic_updates_disabled"]?.boolValue == true else {
                finish(runtime, error: "the automatic extension updater started")
                return
            }
            conditions["automatic_updates_disabled"] = true
            if scenario == "reopen" {
                phase = .installed
                trace("navigate to about:blank")
                host.checkNavigate("about:blank", disposition: "current")
            } else if scenario == "corrupt" {
                guard installed == true else { return }
                phase = .corrupt
                trace("read installed service worker")
                host.checkReadWebStoreWorker(Self.id)
            } else if scenario == "install" {
                phase = .proof
                trace("verify fixture publisher proof")
                host.checkWebStoreFixtureProof(Self.id) { [weak self, weak runtime] valid in
                    MainActor.assumeIsolated {
                        guard let self, let runtime, let host = runtime.host else { return }
                        guard valid else { self.finish(runtime, error: "production CRX3 publisher proof failed"); return }
                        self.conditions["production_publisher_proof"] = true
                        self.openPage(host)
                    }
                }
            } else if scenario == "private" {
                phase = .privateWindow
                trace("open private window")
                host.checkCreateIncognito()
            } else {
                openPage(host)
            }
        case .proof:
            break
        case .corrupt:
            guard installed == true, registry["enabled"]?.boolValue == false,
                  registry["corrupted"]?.boolValue == true else { return }
            conditions["corrupt_disabled"] = true
            finish(runtime)
        case .privateWindow:
            guard let child = runtime.children.first(where: { $0.isPrivateWindow }),
                  let privateHost = child.host, privateHost.isPrivateWindow(), privateHost.hasBrowser() else { return }
            privateRuntime = child
            openPage(privateHost)
        case .page:
            if mode == Self.live {
                guard let tab = tabs.first(where: { tab in
                    guard !tab.isLoading, let url = URL(string: tab.url) else { return false }
                    return url.host == "chromewebstore.google.com" && url.lastPathComponent == Self.id
                }) else { return }
                fixtureTabID = tab.liveId
                trace("Store listing opened; waiting for Add")
                phase = .prompt
                return
            }
            guard let tab = fixtureTab, !tab.isLoading, tab.title == "ararat/ready" else { return }
            fixtureTabID = tab.liveId
            switch scenario {
            case "policy": phase = .policyPrompt
            case "private": phase = .result
            default: phase = .prompt
            }
            startFixture(tab, runtime: runtime)
        case .prompt:
            if fixtureTab?.title.hasPrefix("ararat/result/") == true {
                finish(runtime, error: "Web Store API completed before the permission prompt")
                return
            }
            let action: String
            switch scenario {
            case "cancel": action = "cancel"
            case "close": action = "probe"
            case "install": action = fixtureTab?.title == "ararat/duplicate/refused" ? "accept" : "probe"
            default: action = "accept"
            }
            let dialog = EngineExtensionSettingsHost.shared.checkExtensionDialog(parent: host.window(), action: action)
            guard !dialog.isEmpty else { return }
            guard dialog == "ExtensionInstallDialogView" else {
                finish(runtime, error: "install prompt belongs to the wrong window: " + dialog)
                return
            }
            conditions["permission_prompt_on_source_window"] = true
            if scenario == "install", action == "probe" {
                if !requestedDuplicate, let tab = fixtureTab {
                    requestedDuplicate = true
                    startFixture(tab, runtime: runtime)
                }
                return
            }
            if scenario == "close" {
                trace("close initiating tab")
                settleUntil = ProcessInfo.processInfo.systemUptime + 0.5
                phase = .closed
                host.checkCloseWebStoreTab()
            } else {
                trace(action + " browser permission prompt")
                phase = mode == Self.live ? .installed : .result
            }
        case .policyPrompt:
            if fixtureTab?.title.hasPrefix("ararat/result/") == true {
                finish(runtime, error: "Web Store API completed before the policy dialog closed")
                return
            }
            policyDialog = EngineExtensionSettingsHost.shared.checkExtensionDialog(
                parent: host.window(), action: "close-policy")
            guard !policyDialog.isEmpty else { return }
            guard policyDialog.hasSuffix("/source") else {
                finish(runtime, error: "policy dialog belongs to the wrong window: " + policyDialog)
                return
            }
            conditions["policy_dialog_on_source_window"] = true
            trace("close policy dialog", ["dialog": policyDialog])
            phase = .result
        case .result:
            if scenario == "private" {
                let dialog = EngineExtensionSettingsHost.shared.checkExtensionDialog(
                    parent: tabHost.window(), action: "probe")
                guard dialog.isEmpty else {
                    finish(runtime, error: "private begin showed an install prompt")
                    return
                }
                conditions["private_no_prompt"] = true
            }
            guard let tab = fixtureTab, tab.title.hasPrefix("ararat/result/") else { return }
            let expected: String
            switch scenario {
            case "cancel": expected = "cancelled"
            case "private": expected = "private_refused"
            case "policy": expected = "policy_refused"
            case "interrupted", "invalid": expected = "download_failed"
            default: expected = "duplicate_and_retry_refused"
            }
            guard tab.title == "ararat/result/" + expected else {
                finish(runtime, error: "expected ararat/result/" + expected + ", got " + tab.title)
                return
            }
            if scenario == "install" {
                guard installed == true else { return }
                conditions[expected] = true
                phase = .installed
            } else {
                guard installed == false else { finish(runtime, error: "negative case installed the extension"); return }
                conditions[expected] = true
                finish(runtime)
            }
        case .closed:
            guard tabs.allSatisfy({ $0.liveId != fixtureTabID }),
                  ProcessInfo.processInfo.systemUptime >= settleUntil else { return }
            let dialog = EngineExtensionSettingsHost.shared.checkExtensionDialog(parent: host.window(), action: "probe")
            guard dialog.isEmpty else {
                finish(runtime, error: "install prompt survived the tab close")
                return
            }
            guard installed == false else { return }
            conditions["close_dismissed_without_install"] = true
            finish(runtime)
        case .installed:
            guard registry["from_store"]?.boolValue == true, registry["enabled"]?.boolValue == true else { return }
            guard host.checkStockBrowsers() == 0 else {
                finish(runtime, error: "Store install opened a stock browser")
                return
            }
            conditions["no_stock_browser"] = true
            if scenario != "reopen", postInstallDialog.isEmpty {
                let now = ProcessInfo.processInfo.systemUptime
                if settleUntil == 0 { settleUntil = now + 1 }
                let parent = host.window()
                if mode == Self.fixture {
                    let matches = NSApp.windows.contains { window in
                        window.isVisible && (window.sheetParent === parent || window.parent === parent)
                            && Self.hasPostInstallText(in: window)
                    }
                    conditions["post_install_text"] = matches
                    if !matches && now < settleUntil { return }
                }
                postInstallDialog = EngineExtensionSettingsHost.shared.checkExtensionDialog(
                    parent: parent, action: "post-install")
                if postInstallDialog.isEmpty {
                    guard mode == Self.live, now >= settleUntil else { return }
                } else {
                    guard postInstallDialog.hasSuffix("/source") else {
                        finish(runtime, error: "post-install dialog belongs to the wrong window: " + postInstallDialog)
                        return
                    }
                    conditions["post_install_on_source_window"] = true
                    if mode == Self.fixture, conditions["post_install_text"] != true {
                        finish(runtime, error: "post-install dialog missing Site controls guidance in AXStaticText")
                        return
                    }
                    trace("close post-install dialog", ["dialog": postInstallDialog])
                }
            }
            conditions["store_registry"] = true
            guard let menu = runtime.sidebar?.checkExtensionMenu(Self.id),
                  menu.items.contains(where: { $0.title == "Pin" || $0.title == "Unpin" }) else { return }
            conditions["extensions_menu"] = true
            trace("open Extensions settings")
            runtime.openSettings()
            guard let settings = settingsOwner.settings else {
                finish(runtime, error: "could not prepare Settings")
                return
            }
            settings.checkOpen(paneID: "extensions", shownSpaceID: runtime.snapshot.shownSpaceId)
            phase = .settings
        case .settings:
            guard let probe = settings?.checkProbe(), probe.isVisible, probe.pageID == "extensions",
                  !probe.extensionsLoading, probe.extensionProfile == host.profileDirectory(),
                  let row = probe.extensionRow(id: Self.id), row.enabled, row.canPin,
                  probe.marker(SettingsModel.rowMarker(SettingsModel.extensionRowID(Self.id))) != nil else { return }
            conditions["settings_row"] = true
            if scenario == "reopen" {
                guard row.pinned else { finish(runtime, error: "pin lost after relaunch"); return }
                phase = .pinned
                return
            }
            if !row.pinned {
                guard probe.toggleExtensionPin(Self.id) else { return }
                trace("pin source extension")
            }
            phase = .sourcePinned
        case .sourcePinned:
            guard let probe = settings?.checkProbe(), probe.extensionProfile == host.profileDirectory(),
                  probe.extensionRow(id: Self.id)?.pinned == true else { return }
            guard let other = probe.extensionProfiles.first(where: { $0 != probe.extensionProfile }) else {
                finish(runtime, error: "second Settings profile is missing")
                return
            }
            targetProfile = other
            trace("select target profile", ["profile": other])
            phase = .otherProfile
            host.prepareTransferProfile(other)
            probe.selectExtensionProfile(other)
        case .otherProfile:
            guard let probe = settings?.checkProbe(), probe.isVisible, probe.pageID == "extensions",
                  probe.extensionProfile == targetProfile, probe.extensionProfile != host.profileDirectory(),
                  host.hasBrowser(forProfile: probe.extensionProfile) else { return }
            probe.refreshExtensions()
            guard !probe.extensionsLoading else { return }
            guard probe.extensionRow(id: Self.id) == nil else {
                finish(runtime, error: "extension appeared in another profile")
                return
            }
            conditions["profile_isolation"] = true
            if scenario == "install" {
                guard probe.otherProfilesWithExtension(Self.id) == [host.profileDirectory()],
                      probe.pressInstallExtensionFromOtherProfile(Self.id) else { return }
                trace("press target install switch", ["profile": probe.extensionProfile])
                phase = conditions["settings_close_cancelled"] == true ? .otherProfileCancelPrompt : .otherProfileClosePrompt
                return
            }
            trace("return to source profile")
            probe.selectExtensionProfile(host.profileDirectory())
            phase = .pinned
        case .otherProfileClosePrompt, .otherProfileCancelPrompt, .otherProfileInstallPrompt:
            guard let probe = settings?.checkProbe(), probe.isVisible, probe.extensionProfile == targetProfile,
                  let window = settings?.window,
                  let pending = probe.installingExtension, pending.profile == targetProfile,
                  pending.id == Self.id else { return }
            let action: String
            switch phase {
            case .otherProfileClosePrompt: action = "probe"
            case .otherProfileCancelPrompt: action = "cancel"
            default: action = "accept"
            }
            let sheetVisible = window.attachedSheet?.isVisible == true
            let dialog = EngineExtensionSettingsHost.shared.checkExtensionDialog(
                parent: window, action: sheetVisible ? action : "probe")
            guard !dialog.isEmpty else { return }
            guard dialog == "ExtensionInstallDialogView" else {
                finish(runtime, error: "Settings install prompt belongs to the wrong window: " + dialog)
                return
            }
            guard sheetVisible else { return }
            if phase == .otherProfileClosePrompt {
                trace("close Settings with permission sheet open")
                phase = .otherProfileClosed
                settings?.close()
            } else {
                trace(action + " Settings permission sheet")
                phase = phase == .otherProfileCancelPrompt ? .otherProfileCancelled : .otherProfileInstalled
            }
        case .otherProfileClosed, .otherProfileCancelled:
            guard let probe = settings?.checkProbe(), probe.extensionProfile == targetProfile,
                  !probe.extensionsLoading, probe.installingExtension == nil, settings?.window?.sheets.isEmpty == true,
                  let error = probe.extensionInstallError(Self.id) else { return }
            guard error == "Installation cancelled.", probe.extensionRow(id: Self.id) == nil,
                  probe.otherProfilesWithExtension(Self.id) == [host.profileDirectory()] else {
                finish(runtime, error: "unexpected Settings cancel result: " + error)
                return
            }
            if phase == .otherProfileClosed {
                guard !probe.isVisible else { return }
                let target = probe.extensionProfile
                trace("reopen Settings and select target", ["profile": target])
                settings?.checkOpen(paneID: "extensions", shownSpaceID: runtime.snapshot.shownSpaceId)
                probe.selectExtensionProfile(target)
                conditions["settings_close_cancelled"] = true
                phase = .otherProfile
                return
            }
            guard probe.pressInstallExtensionFromOtherProfile(Self.id) else { return }
            trace("retry target install switch", ["profile": probe.extensionProfile])
            conditions["other_profile_cancelled"] = true
            phase = .otherProfileInstallPrompt
        case .otherProfileInstalled:
            guard let probe = settings?.checkProbe(), probe.isVisible, probe.extensionProfile == targetProfile,
                  !probe.extensionsLoading, probe.installingExtension == nil, settings?.window?.sheets.isEmpty == true
            else { return }
            if let error = probe.extensionInstallError(Self.id) {
                finish(runtime, error: error)
                return
            }
            let installedRows = probe.extensions.filter { $0.id == Self.id }
            let source = EngineExtensionSettingsHost.shared.extensions(profile: host.profileDirectory())
            let sourceRows = source.rows.filter { $0.id == Self.id }
            installChecks = [
                "target_profile_distinct": probe.extensionProfile != host.profileDirectory(),
                "target_one_row": installedRows.count == 1,
                "target_from_store": installedRows.first?.fromWebStore == true,
                "target_enabled": installedRows.first?.enabled == true,
                "target_pinned": installedRows.first?.pinned == true,
                "candidate_removed": probe.otherProfilesWithExtension(Self.id).isEmpty,
                "source_one_row": !source.loading && sourceRows.count == 1,
                "source_from_store": registry["from_store"]?.boolValue == true,
                "source_enabled": registry["enabled"]?.boolValue == true,
                "source_pinned": sourceRows.first?.pinned == true,
            ]
            guard installChecks.values.allSatisfy({ $0 }) else { return }
            conditions["other_profile_installed_once"] = true
            trace("target install completed; return to source", snapshot(runtime))
            probe.selectExtensionProfile(host.profileDirectory())
            phase = .pinned
        case .pinned:
            guard let sidebar = runtime.sidebar, sidebar.bounds.width == sidebar.checkDefaultWidth,
                  let probe = settings?.checkProbe(), probe.extensionProfile == host.profileDirectory(),
                  !probe.extensionsLoading, probe.extensionRow(id: Self.id)?.pinned == true,
                  sidebar.checkRowActionIDs.contains(Self.id), sidebar.checkInFieldActionIDs.isEmpty else { return }
            conditions[scenario == "reopen" ? "relaunch_kept_pin" : "pinned_url_tile"] = true
            settleUntil = ProcessInfo.processInfo.systemUptime + 3
            phase = .idle
        case .idle:
            guard ProcessInfo.processInfo.systemUptime >= settleUntil else { return }
            conditions["observed_idle"] = true
            if scenario == "install" {
                phase = .commit
                trace("commit source profile preferences")
                commitProfile(host.profileDirectory(), runtime: runtime)
            } else {
                guard let probe = settings?.checkProbe(), probe.isVisible,
                      probe.extensionProfile == host.profileDirectory(),
                      probe.pressCheckForExtensionUpdates() else { return }
                trace("press Check for Updates")
                phase = .update
            }
        case .update:
            guard let result = settings?.checkProbe()?.extensionUpdateResult else { return }
            if scenario == "reopen", result.title != "Up to date" {
                finish(runtime, error: "expected Up to date for the unavailable Store item, got \(result.title)")
                return
            }
            conditions["update_check_finished"] = result.succeeded
            finish(runtime, error: result.succeeded ? nil : result.title)
        case .commit:
            break
        }
    }

    private func commitProfile(_ profile: String, runtime: Runtime) {
        guard let symbol = dlsym(Launcher.handle, "AraratCheckCommitProfilePrefs") else {
            finish(runtime, error: "missing profile prefs commit API")
            return
        }
        typealias Commit = @convention(c) (UnsafeRawPointer, @escaping @convention(block) (Bool) -> Void) -> Void
        let commit = unsafeBitCast(symbol, to: Commit.self)
        let directory = profile as NSString
        commit(Unmanaged.passUnretained(directory).toOpaque()) { [weak self, weak runtime] done in
            MainActor.assumeIsolated {
                guard let self, let runtime else { return }
                self.finish(runtime, error: done ? nil : "profile prefs unavailable for relaunch")
            }
        }
    }

    private func openPage(_ host: any ARWindowHostAPI) {
        trace("open Store page", ["profile": host.profileDirectory(), "private": host.isPrivateWindow()])
        phase = .page
        host.checkNavigate(pageURL, disposition: "foreground")
    }

    private func startFixture(_ tab: any ARTabAPI, runtime: Runtime) {
        trace(requestedDuplicate ? "begin duplicate fixture request" : "start fixture", ["tab": tab.liveId])
        tab.checkStartWebStoreFixture { [weak self, weak runtime] started in
            MainActor.assumeIsolated {
                guard let self, let runtime, !started else { return }
                self.finish(runtime, error: "fixture page did not start")
            }
        }
    }

    private func trace(_ event: String, _ details: [String: Any] = [:]) {
        var entry = details
        entry["phase"] = phase.rawValue
        entry["event"] = event
        entry["time"] = Date().timeIntervalSince1970
        if let data = try? JSONSerialization.data(withJSONObject: entry, options: [.sortedKeys]) {
            FileHandle.standardError.write(Data("ararat-webstore-trace ".utf8) + data + Data([10]))
        }
    }

    private func snapshot(_ runtime: Runtime) -> [String: Any] {
        func rows(_ extensions: [SettingsExtension]) -> [[String: Any]] {
            extensions.map { ["id": $0.id, "enabled": $0.enabled, "from_store": $0.fromWebStore,
                              "pinned": $0.pinned, "can_pin": $0.canPin] }
        }
        let host = runtime.host
        var state: [String: Any] = ["has_browser": host?.hasBrowser() == true, "install_checks": installChecks]
        state["active_item"] = host?.activeItemId()
        state["source"] = host?.profileDirectory()
        state["target"] = targetProfile
        state["source_registry"] = host?.checkWebStoreRegistry(Self.id)
        let tabs = (privateRuntime?.host ?? host)?.tabs() as? [any ARTabAPI] ?? []
        state["tabs"] = tabs.map {
            ["id": $0.liveId, "loading": $0.isLoading, "title": $0.title, "url": $0.url] as [String: Any]
        }
        var profiles: [String: [String: Any]] = [:]
        for profile in runtime.snapshot.profiles.map(\.directory) {
            let loaded = host?.hasBrowser(forProfile: profile) == true
            var details: [String: Any] = ["has_browser": loaded]
            if loaded {
                let list = EngineExtensionSettingsHost.shared.extensions(profile: profile)
                details["loading"] = list.loading
                details["installed"] = rows(list.rows)
                details["hidden_ids"] = list.hiddenInstalledIDs.sorted()
            }
            if let session = runtime.adapter?.session {
                details["records"] = session.queue.sync {
                    session.store?.webStoreExtensions(profile: profile).map {
                        ["id": $0.id, "name": $0.name, "has_icon": $0.icon != nil] as [String: Any]
                    }
                }
            }
            profiles[profile] = details
        }
        state["profiles"] = profiles
        let settings = (runtime.root ?? runtime).settings
        if let probe = settings?.checkProbe() {
            state["selected"] = probe.extensionProfile
            state["pane"] = probe.pageID
            state["settings_visible"] = probe.isVisible
            state["settings_key"] = probe.isKey
            state["sheets"] = settings?.window?.sheets.count
            state["attached_sheet_visible"] = settings?.window?.attachedSheet?.isVisible == true
            state["settings_loading"] = probe.extensionsLoading
            state["settings_rows"] = rows(probe.extensions)
            state["candidates"] = probe.otherProfilesWithExtension(Self.id)
            state["installing_profile"] = probe.installingExtension?.profile
            state["installing_id"] = probe.installingExtension?.id
            state["install_error"] = probe.extensionInstallError(Self.id)
            state["update_result"] = probe.extensionUpdateResult?.title
        }
        if let sidebar = runtime.sidebar {
            state["sidebar_width"] = sidebar.bounds.width
            state["sidebar_rows"] = sidebar.checkRowActionIDs
            state["sidebar_in_field"] = sidebar.checkInFieldActionIDs
        }
        return state
    }

    private func finish(_ runtime: Runtime, error: String? = nil) {
        var values: [String: Any] = ["webstore_phase": phase.rawValue, "conditions": conditions]
        if !postInstallDialog.isEmpty { values["post_install_dialog"] = postInstallDialog }
        if !policyDialog.isEmpty { values["policy_dialog"] = policyDialog }
        if let error {
            values["error"] = error
            values["webstore_snapshot"] = snapshot(runtime)
        }
        runtime.finishBrowserCheck(ok: error == nil, values: values)
    }
}
