import AppKit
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
        if Runtime.onboardingCheckMode {
            openOnboardingCheck()
            return
        }
        guard Runtime.onboardingEntryVisible, hasUsableHost, !isPrivateWindow else { return }
        let owner = root ?? self
        if let existing = owner.onboardingWindow, existing.window?.isVisible == true || existing.model.stage == .progress {
            existing.open()
            return
        }
        guard let model = arcImportModel(directory: Self.arcDirectory) else { return }
        let controller = OnboardingWindowController(model: model)
        owner.onboardingWindow = controller
        controller.open()
    }

    func arcImportModel(directory: URL, detector: OnboardingSourceDetector = LaunchServicesSourceDetector()) -> OnboardingModel? {
        guard let workspace, let path = (root ?? self).quitPath, !isPrivateWindow else { return nil }
        return OnboardingModel(storePath: path, workspace: workspace, arcDirectory: directory, detector: detector) { [weak self, weak owner = root ?? self] imported in
            guard let owner else { return }
            if let imported {
                self?.importArcFavicons(directory: directory, profiles: imported.faviconProfiles, backfill: false)
            }
            for window in [owner] + owner.children where !window.isPrivateWindow {
                window.adapter?.refresh()
            }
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
