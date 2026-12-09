import AppKit
import AraratEngineAPI
import AraratUI

@MainActor
final class WebStoreCheck {
    static let fixture = "webstore-fixture"
    nonisolated static let live = "webstore-live"
    static let id = "aapbdbdomjkkjkaonfhkkikfgjllcleb"

    private enum Phase: String {
        case start, proof, privateWindow, page, prompt, policyPrompt, result, closed, installed
        case corrupt, settings, otherProfile, pinned, idle, commit, update
        case otherProfileClosePrompt, otherProfileClosed, otherProfileCancelPrompt, otherProfileCancelled
        case otherProfileInstallPrompt, otherProfileInstalled
    }

    private let mode: String
    private let scenario: String
    private let pageURL: String
    private let deadline: Date
    private var phase = Phase.start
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

    func tick(_ runtime: Runtime) {
        guard Date() < deadline else { finish(runtime, error: "check timed out"); return }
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
                host.checkNavigate("about:blank", disposition: "current")
            } else if scenario == "corrupt" {
                guard installed == true else { return }
                phase = .corrupt
                host.checkReadWebStoreWorker(Self.id)
            } else if scenario == "install" {
                phase = .proof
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
                settleUntil = ProcessInfo.processInfo.systemUptime + 0.5
                phase = .closed
                host.checkCloseWebStoreTab()
            } else {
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
                finish(runtime, error: "unexpected Web Store API result")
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
                if mode == Self.live, settleUntil == 0 { settleUntil = now + 1 }
                postInstallDialog = EngineExtensionSettingsHost.shared.checkExtensionDialog(
                    parent: host.window(), action: "post-install")
                if postInstallDialog.isEmpty {
                    guard mode == Self.live, now >= settleUntil else { return }
                } else {
                    guard postInstallDialog.hasSuffix("/source") else {
                        finish(runtime, error: "post-install dialog belongs to the wrong window: " + postInstallDialog)
                        return
                    }
                    conditions["post_install_on_source_window"] = true
                }
            }
            conditions["store_registry"] = true
            guard let menu = runtime.sidebar?.checkExtensionMenu(Self.id),
                  menu.items.contains(where: { $0.title == "Pin" || $0.title == "Unpin" }) else { return }
            conditions["extensions_menu"] = true
            runtime.openSettings()
            guard let settings = settingsOwner.settings else {
                finish(runtime, error: "could not prepare Settings")
                return
            }
            settings.checkOpen(paneID: "extensions", shownSpaceID: runtime.snapshot.shownSpaceId)
            phase = .settings
        case .settings:
            guard let probe = settings?.checkProbe(), probe.isVisible, probe.pageID == "extensions",
                  probe.extensionProfile == host.profileDirectory(),
                  let row = probe.extensionRow(id: Self.id), row.enabled, row.canPin,
                  probe.marker(SettingsModel.rowMarker(SettingsModel.extensionRowID(Self.id))) != nil else { return }
            conditions["settings_row"] = true
            if scenario == "reopen" {
                guard row.pinned else { finish(runtime, error: "pin lost after relaunch"); return }
                phase = .pinned
                return
            }
            if !row.pinned && !probe.toggleExtensionPin(Self.id) { return }
            guard let other = probe.extensionProfiles.first(where: { $0 != probe.extensionProfile }) else {
                finish(runtime, error: "second Settings profile is missing")
                return
            }
            phase = .otherProfile
            host.prepareTransferProfile(other)
            probe.selectExtensionProfile(other)
        case .otherProfile:
            guard let probe = settings?.checkProbe(), !probe.extensionsLoading,
                  probe.extensionProfile != host.profileDirectory(),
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
                phase = conditions["settings_close_cancelled"] == true ? .otherProfileCancelPrompt : .otherProfileClosePrompt
                return
            }
            probe.selectExtensionProfile(host.profileDirectory())
            phase = .pinned
        case .otherProfileClosePrompt, .otherProfileCancelPrompt, .otherProfileInstallPrompt:
            let action: String
            switch phase {
            case .otherProfileClosePrompt: action = "probe"
            case .otherProfileCancelPrompt: action = "cancel"
            default: action = "accept"
            }
            let dialog = EngineExtensionSettingsHost.shared.checkExtensionDialog(
                parent: settings?.window, action: action)
            guard !dialog.isEmpty else { return }
            guard dialog == "ExtensionInstallDialogView" else {
                finish(runtime, error: "Settings install prompt belongs to the wrong window: " + dialog)
                return
            }
            if phase == .otherProfileClosePrompt {
                phase = .otherProfileClosed
                settings?.close()
            } else {
                phase = phase == .otherProfileCancelPrompt ? .otherProfileCancelled : .otherProfileInstalled
            }
        case .otherProfileClosed, .otherProfileCancelled:
            guard let probe = settings?.checkProbe(), settings?.window?.sheets.isEmpty == true,
                  let error = probe.extensionInstallError(Self.id) else { return }
            guard error == "Installation cancelled.", probe.extensionRow(id: Self.id) == nil,
                  probe.otherProfilesWithExtension(Self.id) == [host.profileDirectory()] else {
                finish(runtime, error: "unexpected Settings cancel result: " + error)
                return
            }
            if phase == .otherProfileClosed {
                guard !probe.isVisible else { return }
                let target = probe.extensionProfile
                settings?.checkOpen(paneID: "extensions", shownSpaceID: runtime.snapshot.shownSpaceId)
                probe.selectExtensionProfile(target)
                conditions["settings_close_cancelled"] = true
                phase = .otherProfile
                return
            }
            guard probe.pressInstallExtensionFromOtherProfile(Self.id) else { return }
            conditions["other_profile_cancelled"] = true
            phase = .otherProfileInstallPrompt
        case .otherProfileInstalled:
            guard let probe = settings?.checkProbe() else { return }
            if let error = probe.extensionInstallError(Self.id) {
                finish(runtime, error: error)
                return
            }
            let installedRows = probe.extensions.filter { $0.id == Self.id }
            guard !installedRows.isEmpty else { return }
            guard installedRows.count == 1, installedRows[0].fromWebStore, installedRows[0].enabled,
                  !installedRows[0].pinned, probe.otherProfilesWithExtension(Self.id).isEmpty,
                  registry["from_store"]?.boolValue == true, registry["enabled"]?.boolValue == true else {
                finish(runtime, error: "Settings did not install one enabled Store extension independently")
                return
            }
            conditions["other_profile_installed_once"] = true
            probe.selectExtensionProfile(host.profileDirectory())
            phase = .pinned
        case .pinned:
            guard let sidebar = runtime.sidebar, sidebar.bounds.width == sidebar.checkDefaultWidth,
                  settings?.checkProbe()?.extensionRow(id: Self.id)?.pinned == true,
                  sidebar.checkRowActionIDs.contains(Self.id), sidebar.checkInFieldActionIDs.isEmpty else { return }
            conditions[scenario == "reopen" ? "relaunch_kept_pin" : "pinned_url_tile"] = true
            settleUntil = ProcessInfo.processInfo.systemUptime + 3
            phase = .idle
        case .idle:
            guard ProcessInfo.processInfo.systemUptime >= settleUntil else { return }
            conditions["observed_idle"] = true
            if scenario == "install" {
                phase = .commit
                commitProfile(host.profileDirectory(), runtime: runtime)
            } else {
                guard let probe = settings?.checkProbe(), probe.isVisible,
                      probe.extensionProfile == host.profileDirectory(),
                      probe.pressCheckForExtensionUpdates() else { return }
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
        phase = .page
        host.checkNavigate(pageURL, disposition: "foreground")
    }

    private func startFixture(_ tab: any ARTabAPI, runtime: Runtime) {
        tab.checkStartWebStoreFixture { [weak self, weak runtime] started in
            MainActor.assumeIsolated {
                guard let self, let runtime, !started else { return }
                self.finish(runtime, error: "fixture page did not start")
            }
        }
    }

    private func finish(_ runtime: Runtime, error: String? = nil) {
        var values: [String: Any] = ["webstore_phase": phase.rawValue, "conditions": conditions]
        if !postInstallDialog.isEmpty { values["post_install_dialog"] = postInstallDialog }
        if !policyDialog.isEmpty { values["policy_dialog"] = policyDialog }
        if let error { values["error"] = error }
        runtime.finishBrowserCheck(ok: error == nil, values: values)
    }
}
