import AppKit
import AraratKit
import SwiftUI

public struct OnboardingSpaceSource: Equatable, Sendable {
    public let id: String
    public let title: String
    public let profileName: String
    public let pinnedCount: Int

    public init(id: String, title: String, profileName: String, pinnedCount: Int) {
        self.id = id
        self.title = title
        self.profileName = profileName
        self.pinnedCount = pinnedCount
    }
}

/// The four Arc files, as strings, plus the fixture's description of what is in them.
public struct OnboardingData: Sendable {
    public let sidebar: String
    public let windows: String
    public let keyBindings: String
    public let routing: String
    public let localState: String?
    public let spaces: [OnboardingSpaceSource]
    var fixturePasswordResults: [OnboardingPasswordResult] = []

    public init(sidebar: String, windows: String, keyBindings: String, routing: String,
                spaces: [OnboardingSpaceSource],
                localState: String? = nil) {
        self.sidebar = sidebar
        self.windows = windows
        self.keyBindings = keyBindings
        self.routing = routing
        self.spaces = spaces
        self.localState = localState
    }
}

public struct OnboardingPasswordResult: Sendable {
    public enum Outcome: Sendable {
        case imported(added: UInt, existing: UInt, conflicts: UInt, neverSaved: UInt, undecryptable: UInt, invalid: UInt)
        case noKey
        case skippedAfterKeychainDenial
        case unsupportedVersion
        case unreadable
        case storeUnavailable
    }

    let profile: String
    let outcome: Outcome
    let directory: String

    public init(profile: String, outcome: Outcome, directory: String? = nil) {
        self.profile = profile
        self.outcome = outcome
        self.directory = directory ?? profile
    }

    public var reportLines: [OnboardingReportLine] {
        let id = "passwords-" + directory
        switch outcome {
        case let .imported(added, existing, conflicts, neverSaved, undecryptable, invalid):
            return [
                .init(id: id, text: "\(profile) passwords: \(added) added, \(existing) existing, \(conflicts) \(conflicts == 1 ? "conflict" : "conflicts")."),
                .init(id: id + "-details", text: "\(neverSaved) Never \(neverSaved == 1 ? "row" : "rows") skipped, \(undecryptable) unreadable, \(invalid) invalid.")
            ]
        case .noKey:
            return [.init(id: id, text: "\(profile): Access to Arc Safe Storage was not allowed")]
        case .skippedAfterKeychainDenial:
            return [.init(id: id, text: "\(profile) passwords were not read: Keychain access denied.")]
        case .unsupportedVersion:
            return [.init(id: id, text: "\(profile): Unsupported Arc password database version")]
        case .unreadable:
            return [.init(id: id, text: "\(profile): Arc passwords could not be read.")]
        case .storeUnavailable:
            return [.init(id: id, text: "\(profile): Ararat’s password store was unavailable.")]
        }
    }
}

/// O6: a shipping build lists Arc as a source only when Arc.app is installed. The lookup is
/// LaunchServices by bundle id and reads no file and no count.
public protocol OnboardingSourceDetector: AnyObject {
    func isArcInstalled() -> Bool
}

public final class LaunchServicesSourceDetector: OnboardingSourceDetector {
    public init() {}
    public func isArcInstalled() -> Bool {
        NSWorkspace.shared.urlForApplication(withBundleIdentifier: "company.thebrowser.Browser") != nil
    }
}

/// Screen 4's one seam: the button asks this setter to make Ararat the default browser. A check
/// injects a fake and asserts the call, so neither the VM nor the host's handler changes.
public protocol DefaultBrowserSetter {
    func requestDefaultBrowser()
}

public struct LaunchServicesDefaultBrowser: DefaultBrowserSetter {
    private let setDefaultApplication: (URL, String, @escaping (Error?) -> Void) -> Void

    public init() {
        self.init(setDefaultApplication: { app, scheme, completion in
            NSWorkspace.shared.setDefaultApplication(at: app, toOpenURLsWithScheme: scheme) { completion($0) }
        })
    }

    init(setDefaultApplication: @escaping (URL, String, @escaping (Error?) -> Void) -> Void) {
        self.setDefaultApplication = setDefaultApplication
    }

    public func requestDefaultBrowser() {
        // Why not request https too: macOS changes both handlers with one http confirmation.
        setDefaultApplication(Bundle.main.bundleURL, "http") { _ in }
    }
}

/// The done screen's six counts. Five come from the imported snapshot, the routes from the
/// report's `imported_rules`, so the line can only say what the import produced.
public struct OnboardingSummary: Equatable, Sendable {
    public let spaces: Int
    public let pinnedTabs: Int
    public let folders: Int
    public let favourites: Int
    public let looks: Int
    public let routes: Int

    public init(spaces: Int, pinnedTabs: Int, folders: Int, favourites: Int, looks: Int, routes: Int) {
        self.spaces = spaces
        self.pinnedTabs = pinnedTabs
        self.folders = folders
        self.favourites = favourites
        self.looks = looks
        self.routes = routes
    }

    /// The report alone: the import counts these from the workspace it produced, so a store that
    /// held spaces before the import cannot inflate them. Routes are the routing import's
    /// `imported_rules`.
    init(report: ImportReport) {
        spaces = Int(report.spaces)
        pinnedTabs = Int(report.pinnedTabs)
        folders = Int(report.folders)
        favourites = Int(report.favouriteTabs)
        looks = Int(report.spacesWithLook)
        routes = Int(report.importedRules)
    }

    /// F-Import screen 6's line, with each count's noun.
    public var line: String {
        "\(spaces) \(spaces == 1 ? "space" : "spaces") · \(pinnedTabs) pinned tabs · "
            + "\(folders) \(folders == 1 ? "folder" : "folders") · \(favourites) favourites · "
            + "\(looks) \(looks == 1 ? "look" : "looks") · \(routes) \(routes == 1 ? "route" : "routes")"
    }
}

/// One "Imported differently" row. Only the report's own counters produce one.
public struct OnboardingReportLine: Equatable, Identifiable, Sendable {
    public let id: String
    public let text: String
    public init(id: String, text: String) {
        self.id = id
        self.text = text
    }
}

public enum OnboardingImportChoice: String, CaseIterable, Sendable {
    case workspace = "Workspace"
    case history = "History"
    case passwords = "Passwords"
}

@MainActor
public final class OnboardingModel: NSObject, ObservableObject {
    public enum Stage: Equatable {
        case whatToImport
        case checkingImport
        case importUnavailable(String)
        case defaultBrowser
        case receiving
        case confirmImport(String)
        case progress
        case done
        case error(String, mayHaveImported: Bool)
    }

    @Published public private(set) var stage: Stage = .whatToImport {
        didSet { onChange?() }
    }
    @Published public private(set) var summary: OnboardingSummary?
    @Published public private(set) var lines: [OnboardingReportLine] = []
    var workspaceRefused: Bool { lines.contains { $0.id == "workspace-refused" } }
    public private(set) var report: ImportReport?
    /// Screen 4's fake-call count: the model counts the setter it was given, so the check reads
    /// one number whether the setter is the fake or the LaunchServices one.
    public private(set) var defaultBrowserCalls = 0

    // Why not make this immutable: the check walks multiple fixtures through the same window.
    public var data: OnboardingData
    public let storePath: String
    public let detector: OnboardingSourceDetector
    public let defaultBrowser: DefaultBrowserSetter
    /// The window redraws when the stage moves; the check calls the same path directly.
    public var onChange: (() -> Void)?
    /// Where the progress screen hands its one import. The default is the next main run-loop turn;
    /// a check injects a holding scheduler, because a screenshot's `waitUntilExit()` spins the
    /// default run loop and would otherwise run the import under the capture.
    public typealias ImportScheduler = @MainActor (@escaping @MainActor () -> Void) -> Void
    public let schedule: ImportScheduler
    public var onFinish: (() -> Void)?
    public typealias ImportBrowserData = @MainActor (
        Set<OnboardingImportChoice>, [ArcFaviconProfile], WorkspaceSnapshot
    ) async -> [OnboardingReportLine]

    public private(set) var importChoices = Set(OnboardingImportChoice.allCases)
    var syncActive = false
    var hasEarlierArcImport = false
    var canChooseImport: Bool { stage == .whatToImport && !checkingExistingSpaces }
    public var canImport: Bool { canChooseImport && !importChoices.isEmpty }
    private var checkingExistingSpaces = false
    private var prepareDirectory: ((@escaping WorkspaceAdapter.Completion<PreparedArcImport>) -> Void)?
    private var workspace: WorkspaceAdapter?
    private var workspaceChanged: ((ImportResult?) -> Void)?
    private var importBrowserData: ImportBrowserData?
    private var prepared: PreparedArcImport?
    private var previewSpaces: [OnboardingSpaceSource]?
    private var importCheckGeneration = 0
    private var wantsDefaultBrowser = false
    private var importingBrowserData = false
    public var usesArcDirectory: Bool { prepareDirectory != nil }

    var finishWithoutImportTitle: String {
        if case .error(_, true) = stage { return "Close" }
        return "Start Without Import"
    }

    static let arcNotFoundMessage = "Arc was not found on this Mac"

    public init(storePath: String, data: OnboardingData,
                detector: OnboardingSourceDetector = LaunchServicesSourceDetector(),
                defaultBrowser: DefaultBrowserSetter = LaunchServicesDefaultBrowser(),
                schedule: @escaping ImportScheduler = OnboardingModel.runLoopScheduler) {
        self.storePath = storePath
        self.data = data
        self.detector = detector
        self.defaultBrowser = defaultBrowser
        self.schedule = schedule
        super.init()
        restart()
    }

    public convenience init(storePath: String, workspace: WorkspaceAdapter, arcDirectory: URL,
                            detector: OnboardingSourceDetector = LaunchServicesSourceDetector(),
                            defaultBrowser: DefaultBrowserSetter = LaunchServicesDefaultBrowser(),
                            importBrowserData: @escaping ImportBrowserData,
                            workspaceChanged: @escaping @MainActor @Sendable (ImportResult?) -> Void) {
        self.init(storePath: storePath, data: OnboardingData(sidebar: "", windows: "", keyBindings: "",
                                                            routing: "", spaces: []),
                  detector: detector, defaultBrowser: defaultBrowser)
        prepareDirectory = { completion in
            workspace.prepareArcImport(directory: arcDirectory, completion: completion)
        }
        self.workspace = workspace
        self.workspaceChanged = workspaceChanged
        self.importBrowserData = importBrowserData
        checkingExistingSpaces = stage == .whatToImport
        previewArcSpaces()
    }

    /// The shipping path: the import runs on the next main run-loop turn, so the window can draw
    /// the progress screen first. Not a timer.
    @MainActor
    public static func runLoopScheduler(_ block: @escaping @MainActor () -> Void) {
        RunLoop.main.perform(inModes: [.common, .modalPanel]) {
            MainActor.assumeIsolated { block() }
        }
    }

    public var dotIndex: Int? {
        switch stage {
        case .whatToImport, .checkingImport, .importUnavailable: return 2
        case .defaultBrowser: return 3
        case .receiving, .confirmImport, .progress: return 4
        default: return nil
        }
    }

    public var spaceRows: [OnboardingSpaceSource] { previewSpaces ?? data.spaces }

    public func setImportChoice(_ choice: OnboardingImportChoice, enabled: Bool) {
        guard canChooseImport else { return }
        if enabled {
            importChoices.insert(choice)
        } else {
            importChoices.remove(choice)
        }
    }

    // MARK: - Navigation

    public func advance() {
        switch stage {
        case .importUnavailable(Self.arcNotFoundMessage): restart()
        case .whatToImport where canImport, .importUnavailable: checkImportFiles()
        case .defaultBrowser: enterProgress()
        default: break
        }
    }

    public func startFresh() { onFinish?() }

    func importAnyway() {
        guard case .confirmImport = stage else { return }
        enterProgress(mode: .confirmed)
    }

    public func restart() {
        prepared = nil
        previewSpaces = nil
        checkingExistingSpaces = false
        importCheckGeneration += 1
        wantsDefaultBrowser = false
        summary = nil
        lines = []
        report = nil
        importChoices = Set(OnboardingImportChoice.allCases)
        syncActive = false
        hasEarlierArcImport = false
        guard detector.isArcInstalled() else {
            stage = .importUnavailable(Self.arcNotFoundMessage)
            return
        }
        checkingExistingSpaces = prepareDirectory != nil
        stage = .whatToImport
        previewArcSpaces()
    }

    public func setAsDefault() {
        guard stage == .defaultBrowser else { return }
        wantsDefaultBrowser = true
        advance()
    }

    /// The same advance for "Not Now", without touching the setter.
    public func notNow() { advance() }

    private func checkImportFiles() {
        prepared = nil
        guard detector.isArcInstalled() else {
            stage = .importUnavailable(Self.arcNotFoundMessage)
            return
        }
        importCheckGeneration += 1
        let generation = importCheckGeneration
        stage = .checkingImport
        let checked: WorkspaceAdapter.Completion<PreparedArcImport> = { [weak self] result in
            guard let self, self.stage == .checkingImport, self.importCheckGeneration == generation else { return }
            switch result {
            case .success(let prepared):
                self.prepared = prepared
                self.stage = .defaultBrowser
            case .failure(CoreError.Store(let message)), .failure(CoreError.Sync(let message, _)):
                self.stage = .importUnavailable(message)
            case .failure(let error):
                self.stage = .importUnavailable(error.localizedDescription)
            }
        }
        if let prepareDirectory {
            prepareDirectory(checked)
        } else {
            checked(Result {
                let files = ArcImportFiles(data: data)
                let preview = try files.preview()
                return PreparedArcImport(syncActive: false, files: files, preview: preview, existingProfiles: [], snapshot: preview.snapshot)
            })
        }
    }

    private func previewArcSpaces() {
        guard checkingExistingSpaces, let prepareDirectory else { return }
        importCheckGeneration += 1
        let generation = importCheckGeneration
        prepareDirectory { [weak self] result in
            guard let self, self.stage == .whatToImport, self.importCheckGeneration == generation else { return }
            self.checkingExistingSpaces = false
            if case .success(let prepared) = result {
                self.syncActive = prepared.syncActive
                self.hasEarlierArcImport = !prepared.existingProfiles.isEmpty
                if self.hasEarlierArcImport { self.importChoices.remove(.workspace) }
                let snapshot = prepared.preview.snapshot
                self.previewSpaces = snapshot.spaces.map { space in
                    OnboardingSpaceSource(id: space.id, title: space.title,
                                         profileName: snapshot.profileDisplayName(space.profileName),
                                         pinnedCount: Int(space.pinnedCount))
                }
            }
            self.onChange?()
        }
    }

    // MARK: - The import (screen 5)

    private func receiveBeforeImport() {
        importCheckGeneration += 1
        let generation = importCheckGeneration
        stage = .receiving
        let finish: @MainActor @Sendable (Bool) -> Void = { [weak self] current in
            guard let self, self.stage == .receiving, self.importCheckGeneration == generation else { return }
            if current { self.enterProgress(mode: .received) }
            else { self.stage = .confirmImport("Sync couldn’t finish") }
        }
        guard let sync = workspace?.workspaceSync else { finish(false); return }
        let deadline = ContinuousClock.now + .seconds(10)
        sync.receiveBeforeImport(until: deadline, completion: finish)
        Task {
            try await Task.sleep(until: deadline, clock: .continuous)
            finish(false)
        }
    }

    private func enterProgress(mode: ArcImportMode = .local) {
        if mode == .local, importChoices.contains(.workspace), prepared?.syncActive == true {
            receiveBeforeImport()
            return
        }
        summary = nil
        lines = []
        report = nil
        importingBrowserData = !importChoices.contains(.workspace)
        stage = .progress
        schedule { [weak self] in self?.performImport(mode: mode) }
    }

    public var currentImportStep: String? {
        switch stage {
        case .checkingImport: return "Checking Arc files"
        case .receiving: return "Receiving changes from your other Macs"
        case .progress:
            guard importingBrowserData else { return "Importing workspace" }
            return "Importing \(selectedBrowserDataNames)"
        default: return nil
        }
    }

    private var selectedBrowserDataNames: String {
        OnboardingImportChoice.allCases
            .filter { $0 != .workspace && importChoices.contains($0) }
            .map { $0.rawValue.lowercased() }
            .joined(separator: " and ")
    }

    private func performImport(mode: ArcImportMode) {
        guard stage == .progress, let prepared else { return }
        let files = prepared.files
        if let workspace {
            if importChoices.contains(.workspace) {
                workspace.importArc(files: files, mode: mode) { [weak self] result in
                    guard let self else { return }
                    switch result {
                    case .success(nil):
                        if mode == .local { self.receiveBeforeImport() }
                        else { self.stage = .confirmImport("These Arc items are already here") }
                    case .success(let result?):
                        let imported = self.acceptedWorkspace(result)
                        if let imported { self.workspaceChanged?(imported) }
                        self.finishShippingImport(imported, prepared: prepared)
                    case .failure(let error):
                        self.workspaceChanged?(nil)
                        self.stage = Self.errorStage(error)
                    }
                }
            } else {
                finishShippingImport(nil, prepared: prepared)
            }
            return
        }
        guard importChoices.contains(.workspace) else {
            finishImport(nil)
            return
        }
        do {
            let store = try WorkspaceStore.open(path: storePath)
            guard let result = try files.apply(to: store, windowID: "onboarding", mode: mode) else {
                receiveBeforeImport()
                return
            }
            finishImport(acceptedWorkspace(result))
        } catch {
            stage = Self.errorStage(error)
        }
    }

    private func acceptedWorkspace(_ result: ImportResult) -> ImportResult? {
        guard let reason = result.workspaceRefusal else { return result }
        importChoices.remove(.workspace)
        lines.append(.init(id: "workspace-refused", text: reason))
        return nil
    }

    private func finishShippingImport(_ imported: ImportResult?, prepared: PreparedArcImport) {
        let choices = importChoices
        guard !choices.subtracting([.workspace]).isEmpty, let importBrowserData else {
            finishImport(imported)
            return
        }
        importingBrowserData = true
        onChange?()
        let profiles: [ArcFaviconProfile]
        let skipped: [OnboardingReportLine]
        if let imported {
            profiles = imported.faviconProfiles
            skipped = []
        } else {
            let known = Set(prepared.snapshot.profiles.map(\.directory))
            let candidates = prepared.preview.faviconProfiles
            profiles = candidates.filter { known.contains($0.directory) }
            let kinds = selectedBrowserDataNames
            let verb = choices == [.history] ? "was" : "were"
            let explanation = workspaceRefused
                ? "\(kinds) \(verb) not imported, because this profile isn't on this Mac."
                : "import the workspace first to bring this profile’s \(kinds)."
            skipped = candidates.filter { !known.contains($0.directory) }.map { profile in
                let name = prepared.preview.snapshot.profileDisplayName(profile.directory)
                return .init(id: "profile-skipped-" + profile.directory, text: "\(name): \(explanation)")
            }
        }
        let snapshot = imported?.snapshot ?? prepared.snapshot
        Task { @MainActor in
            let dataLines = profiles.isEmpty ? [] : await importBrowserData(choices, profiles, snapshot)
            finishImport(imported, dataLines: dataLines + skipped)
        }
    }

    private func finishImport(_ imported: ImportResult?,
                              dataLines: [OnboardingReportLine] = []) {
        let report = imported?.report
        self.report = report
        if let imported {
            summary = OnboardingSummary(report: imported.report)
            lines = (prepared?.files.warnings ?? []).enumerated().map {
                OnboardingReportLine(id: "read-error-\($0.offset)", text: $0.element)
            }
            lines += Self.reportLines(imported.report, profileName: imported.snapshot.profileDisplayName)
        }
        lines += dataLines
        if importChoices.contains(.passwords) {
            lines += data.fixturePasswordResults.flatMap(\.reportLines)
        }
        prepared = nil
        if wantsDefaultBrowser {
            wantsDefaultBrowser = false
            defaultBrowser.requestDefaultBrowser()
            defaultBrowserCalls += 1
        }
        stage = .done
    }

    public func retry() {
        guard case .error = stage else { return }
        enterProgress()
    }

    /// Screen 7's "Copy Details": the ImportError's message, the only detail there is (D10).
    public func copyDetails() {
        let message: String
        switch stage {
        case .error(let reason, _), .importUnavailable(let reason): message = reason
        default: return
        }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(message, forType: .string)
    }

    /// The "Imported differently" rows, in the board's order, each from its own counter. A zero
    /// counter draws nothing.
    static func reportLines(_ report: ImportReport, profileName: (String) -> String = { $0 }) -> [OnboardingReportLine] {
        var lines: [OnboardingReportLine] = []
        if let error = report.windowsError { lines.append(.init(id: "windows-error", text: "StorableWindows.json: \(error)")) }
        if let error = report.keyBindingsError { lines.append(.init(id: "bindings-error", text: "StorableKeyBindings.json: \(error)")) }
        if let error = report.linkRoutingError { lines.append(.init(id: "routing-error", text: "StorableLinkRouting.json: \(error)")) }
        func add(_ id: String, _ count: Int, _ text: (Int) -> String) {
            guard count > 0 else { return }
            lines.append(OnboardingReportLine(id: id, text: text(count)))
        }
        add("peeked", Int(report.peekedFolders)) {
            "\($0) \($0 == 1 ? "folder was" : "folders were") peeked in Arc. They are closed here."
        }
        add("folder-states", Int(report.differingFolderStates)) {
            "\($0) \($0 == 1 ? "folder was" : "folders were") open in one Arc window and closed in another. "
                + "Here \($0 == 1 ? "it follows" : "they follow") the first window."
        }
        add("looks", Int(report.unknownSpaceLooks)) {
            "\($0) \($0 == 1 ? "space had a look" : "spaces had looks") Ararat could not read, so "
                + ($0 == 1 ? "it was" : "they were") + " left out."
        }
        for (profile, count) in report.skippedFavouritesByProfile.sorted(by: { $0.key < $1.key }) {
            add("favourites-\(profile)", Int(count)) {
                "\($0) \($0 == 1 ? "favourite was" : "favourites were") skipped from “\(profileName(profile))” because the profile had no imported space."
            }
        }
        add("profile-routes", Int(report.skippedProfileDestinations)) {
            "\($0) \($0 == 1 ? "route sent" : "routes sent") links to a profile. "
                + ($0 == 1 ? "It was" : "They were") + " skipped."
        }
        add("unknown-routes", Int(report.skippedUnknownDestinations)) {
            "\($0) \($0 == 1 ? "route had" : "routes had") a destination Ararat does not know. "
                + ($0 == 1 ? "It was" : "They were") + " skipped."
        }
        add("unknown-styles", Int(report.skippedUnknownStyles)) {
            "\($0) \($0 == 1 ? "route used a match style" : "routes used match styles") Ararat does not know. "
                + ($0 == 1 ? "It was" : "They were") + " skipped."
        }
        add("malformed-rules", Int(report.malformedRules)) {
            "\($0) \($0 == 1 ? "route was" : "routes were") malformed and left out."
        }
        add("key-bindings", Int(report.skippedKeyBindings)) {
            "\($0) custom \($0 == 1 ? "keyboard shortcut was" : "keyboard shortcuts were") not imported."
        }
        add("dates", Int(report.skippedDates)) {
            "\($0) \($0 == 1 ? "date was" : "dates were") out of range and not kept."
        }
        add("window-ids", Int(report.unknownWindowIds)) {
            "\($0) \($0 == 1 ? "id in the windows file named" : "ids in the windows file named") no known row and "
                + ($0 == 1 ? "was" : "were") + " ignored."
        }
        add("window-entries", Int(report.malformedWindowEntries)) {
            "\($0) \($0 == 1 ? "entry in the windows file was" : "entries in the windows file were") malformed and ignored."
        }
        // `imported_rules` is the summary's route count, not a difference.
        return lines
    }

    private static func errorStage(_ error: Error) -> Stage {
        switch error as? CoreError {
        case .Store(let message), .Sync(let message, _):
            return .error(message, mayHaveImported: true)
        case .Edit(let message), .Import(let message), .Live(let message), .NewerData(let message):
            return .error(message, mayHaveImported: false)
        case nil:
            return .error(error.localizedDescription, mayHaveImported: false)
        }
    }
}
