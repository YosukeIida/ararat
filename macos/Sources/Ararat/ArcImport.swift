import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

extension Runtime {
    static var arcDirectory: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Arc", isDirectory: true)
    }

    static var onboardingCheckMode: Bool {
        CommandLine.arguments.contains { $0.hasPrefix("--ararat-check=") || $0.hasPrefix("--ararat-screen=") }
    }

    static var onboardingEntryVisible: Bool {
        onboardingEntryVisible(checkMode: onboardingCheckMode, detector: LaunchServicesSourceDetector())
    }

    static func onboardingEntryVisible(checkMode: Bool, detector: OnboardingSourceDetector) -> Bool {
        checkMode || detector.isArcInstalled()
    }

    func openOnboarding() {
        guard hasUsableHost, !isPrivateWindow else { return }
        let owner = root ?? self
        if let existing = owner.onboardingWindow {
            existing.open()
            return
        }
        if Runtime.onboardingCheckMode {
            openOnboardingCheck()
            return
        }
        guard let model = arcImportModel(directory: Self.arcDirectory) else { return }
        owner.presentOnboarding(model)
    }

    func presentOnboarding(_ model: OnboardingModel) {
        let controller = OnboardingWindowController(model: model)
        controller.onDismiss = { [weak self] in self?.onboardingWindow = nil }
        onboardingWindow = controller
        controller.open()
    }

    private var arcImportWindow: Runtime? {
        windowTree.first { !$0.isPrivateWindow && $0.hasUsableHost }
    }

    func arcImportModel(directory: URL, detector: OnboardingSourceDetector = LaunchServicesSourceDetector()) -> OnboardingModel? {
        guard let workspace, let path = (root ?? self).quitPath, !isPrivateWindow else { return nil }
        return OnboardingModel(storePath: path, workspace: workspace, arcDirectory: directory, detector: detector) {
            [weak owner = root ?? self] choices, profiles, snapshot in
            var lines: [OnboardingReportLine] = []
            var keychainDenied = false
            for profile in profiles {
                let name = snapshot.profileDisplayName(profile.directory)
                guard let self = owner?.arcImportWindow, let host = self.host,
                      self.isRegisteredProfile(profile.directory) else {
                    lines.append(.init(id: "profile-skipped-" + profile.directory, text: "\(name): the destination profile is unavailable."))
                    continue
                }
                if choices.contains(.history) {
                    lines.append(await self.importArcHistory(directory: directory, profile: profile.directory,
                                                             name: name, host: host))
                }
                if choices.contains(.passwords) {
                    let outcome: OnboardingPasswordResult.Outcome
                    if keychainDenied {
                        outcome = .skippedAfterKeychainDenial
                    } else {
                        outcome = await self.importArcPasswords(directory: directory, profile: profile.directory)
                        if case .noKey = outcome { keychainDenied = true }
                    }
                    lines += OnboardingPasswordResult(profile: name, outcome: outcome, directory: profile.directory).reportLines
                }
            }
            return lines
        } workspaceChanged: { [weak owner = root ?? self] imported in
            guard let owner else { return }
            if let imported {
                owner.arcImportWindow?.importArcFavicons(directory: directory, profiles: imported.faviconProfiles, backfill: false)
            }
            for window in [owner] + owner.children where !window.isPrivateWindow {
                window.adapter?.refresh()
            }
        }
    }

    private func importArcHistory(directory: URL, profile: String, name: String,
                                  host: any ARWindowHostAPI) async -> OnboardingReportLine {
        await withCheckedContinuation { continuation in
            host.importArcHistory(from: directory.path, profileDirectory: profile, createProfile: true) { status, counts in
                let text: String
                switch status {
                case .imported:
                    text = "\(name) history: \(counts.added) added, \(counts.existing) existing, \(counts.expired) skipped by retention."
                case .unreadable:
                    text = "\(name): Arc history could not be read."
                default:
                    text = counts.added == 0 ? "\(name): Ararat’s history store was unavailable."
                        : "\(name) history: \(counts.added) added before the history store became unavailable."
                }
                continuation.resume(returning: OnboardingReportLine(id: "history-" + profile, text: text))
            }
        }
    }

    private func importArcPasswords(directory: URL, profile: String) async -> OnboardingPasswordResult.Outcome {
        await withCheckedContinuation { continuation in
            func finish(_ outcome: OnboardingPasswordResult.Outcome) {
                continuation.resume(returning: outcome)
            }
            let start: ((any ARPasswordsAPI)?) -> Void = { handle in
                guard let handle else {
                    finish(.storeUnavailable)
                    return
                }
                let source = directory.appendingPathComponent("User Data").appendingPathComponent(profile)
                    .appendingPathComponent("Login Data")
                handle.importArcPasswords(from: source.path) { status, counts in
                    withExtendedLifetime(handle) {
                        switch status {
                        case .imported:
                            finish(.imported(added: counts.added, existing: counts.existing,
                                             conflicts: counts.conflicts, neverSaved: counts.neverSaved,
                                             undecryptable: counts.undecryptable, invalid: counts.invalid))
                        case .noKey: finish(.noKey)
                        case .unsupportedVersion: finish(.unsupportedVersion)
                        case .unreadable: finish(.unreadable)
                        default: finish(.storeUnavailable)
                        }
                    }
                }
            }
            if let handle = passwordsHandle(profile: profile, loaded: start) { start(handle) }
        }
    }

    func backfillArcFavicons(directory: URL) {
        guard !isPrivateWindow else { return }
        workspace?.arcFaviconBackfill(directory: directory) { [weak self] result in
            guard case .success(let profiles) = result else { return }
            self?.importArcFavicons(directory: directory, profiles: profiles, backfill: true)
        }
    }

    private func importArcFavicons(directory: URL, profiles: [ArcFaviconProfile], backfill: Bool) {
        guard let host, !isPrivateWindow else { return }
        for profile in profiles {
            host.importArcFavicons(from: directory.path, profileDirectory: profile.directory,
                                   pageURLs: profile.pageUrls, backfill: backfill) { _ in }
        }
    }
}
