import AraratEngineAPI
import AraratKit
import Combine
import Darwin
import Foundation

@MainActor
final class ProfileDeletion: ObservableObject {
    enum State: Equatable {
        case idle, running(String, ARProfileDeletionPhase), cancelled(String), cancelling(String), cancellationCompleted(String, registered: Bool), deleted(String, String), failed(String, String), blocked(String, String)
    }

    @Published private(set) var state = State.idle
    let engine: any ARProfileDeletionAPI
    private let userData: URL
    let path: String
    let usesDefaultPath: Bool
    private let checkScenario: ProfileDeleteFixture.Scenario?
    let session: WorkspaceSession
    private var registration: (id: UUID, directory: String)?
    var openProfile: (String, @escaping ((any ARPasswordsAPI)?) -> Void) -> Void = { directory, completion in
        guard let symbol = dlsym(Launcher.handle, "AraratPasswords") else { completion(nil); return }
        if let handle = Runtime.openPasswords(symbol, profile: directory, loaded: completion) { completion(handle) }
    }
    var pending: PendingProfileDeletion? { session.queue.sync { session.store?.pendingProfileDeletion() } }

    nonisolated static func requestedPath(_ arguments: [String]) -> String? {
        let options = PasswordsStoreCheck.guardOptions(arguments)
        let guarded = options.contains("--ararat-screen=password-prompt")
            || options.contains("--ararat-screen=passwords-touch-id")
        return (guarded ? options : arguments).first { $0.hasPrefix("--ararat-db=") }.map { String($0.dropFirst(12)) }
    }

    static func workspacePath(userData: String, arguments: [String]) -> String {
        requestedPath(arguments) ?? URL(fileURLWithPath: userData).appendingPathComponent("Ararat/workspace.sqlite").path
    }

    init(engine: any ARProfileDeletionAPI, userData: String, arguments: [String],
         checkScenario: ProfileDeleteFixture.Scenario?) throws {
        self.engine = engine
        self.userData = URL(fileURLWithPath: userData, isDirectory: true)
        session = WorkspaceSession(userData: self.userData)
        self.checkScenario = checkScenario
        usesDefaultPath = Self.requestedPath(arguments) == nil
        path = Self.workspacePath(userData: userData, arguments: arguments)
        var blocked: [String] = []
        var fallback: String?
        var info = stat()
        let exists = lstat(path, &info) == 0
        if !exists && errno != ENOENT {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
        if arguments.contains("--ararat-check=media-store") {
            session.store = try WorkspaceStore.openBrowser(path: path, enableInitialShortcut: false)
        }
        if exists {
            CheckLaunch.current?.mark("store-open")
            let store = try session.openRegularStore(path: path)
            CheckLaunch.current?.mark("store-opened")
            blocked = store.blockedProfileDirectories()
            if !blocked.isEmpty {
                let snapshot = store.snapshot(windowId: "")
                fallback = pending?.fallback ?? snapshot.spaces.first {
                    store.isRegularProfileRegistered(directory: $0.profileName)
                }?.profileName ?? snapshot.profiles.first?.directory
                guard let fallback, store.isRegularProfileRegistered(directory: fallback) else {
                    throw CoreError.Store(message: "No registered profile can open this workspace.")
                }
                try Self.verifyNames([fallback], store: store)
            }
        }
        engine.configureBlocked(blocked, pending: pending?.directory, fallback: fallback, checkpointForCheck: checkScenario?.rawValue)
    }

    private static func verifyNames(_ names: [String], store: WorkspaceStore) throws {
        let directories = store.snapshot(windowId: "").profileDirectories + store.blockedProfileDirectories()
        for name in names {
            let alias = directories.contains {
                !$0.utf8.elementsEqual(name.utf8)
                    && $0.compare(name, options: .caseInsensitive, locale: Locale(identifier: "en_US_POSIX")) == .orderedSame
            }
            guard !alias else { throw CoreError.Store(message: "The profile directory has more than one registered spelling.") }
        }
    }

    private func withStore<T>(_ body: (WorkspaceStore) throws -> T) throws -> T {
        try session.queue.sync {
            guard let store = session.store else { throw CoreError.Store(message: "The workspace is unavailable.") }
            return try body(store)
        }
    }

    func preview(directory: String) throws -> ProfileDeletionPreview {
        try withStore { store in
            let preview = try store.previewProfileDeletion(directory: directory, registered: engine.regularDirectories())
            try Self.verifyNames([preview.directory, preview.fallback], store: store)
            return preview
        }
    }

    func confirm(_ preview: ProfileDeletionPreview) throws {
        guard pending == nil else { throw CoreError.Store(message: "Another profile deletion is pending.") }
        guard let id = preview.logicalProfileId, try withStore({ $0.logicalProfileId(directory: preview.directory) }) == id else {
            throw CoreError.Store(message: "The logical profile changed. Confirm deletion again.")
        }
        try run(preview)
    }

    func retry() throws {
        if case .cancelling = state { throw CoreError.Store(message: "Cancellation is in progress.") }
        if case .blocked(_, let message) = state { throw CoreError.Store(message: message) }
        try run(nil)
    }

    func reconcileAtStartup(reportRegistryError: (Error) -> Void) {
        defer { session.workspaceSync?.startForApplication() }
        let directories = engine.regularDirectories()
        if !directories.isEmpty {
            do {
                try withStore { try $0.registerRegularProfiles(directories: directories) }
            } catch {
                reportRegistryError(error)
            }
        }
        let confirmed = (try? withStore { $0.confirmedProfileDirectories() }) ?? []
        if !confirmed.isEmpty {
            var reuseError: Error?
            engine.reconcileReusedDirectories(confirmed) { [self] reused in
                do {
                    try withStore { try $0.reconcileRegularProfiles(directories: [], reused: reused) }
                    return true
                } catch {
                    reuseError = error
                    return false
                }
            }
            if let reuseError { reportRegistryError(reuseError) }
        }
        guard let pending else { return }
        do {
            try run(nil)
        } catch {
            state = .failed(pending.directory, String(describing: error))
        }
    }

    @discardableResult
    func cancelRegistration() -> Bool {
        guard let directory = registration?.directory else { return false }
        registration = nil
        state = .cancelled(directory)
        return true
    }

    func cancel() {
        if cancelRegistration() { return }
        guard case .blocked(let directory, _) = state else { engine.cancel(); return }
        guard pending?.directory == directory else { return }
        state = .cancelling(directory)
        var storeError: Error?
        var keptRegistration: Bool?
        engine.cancelBlockedDirectory(directory) { [self] registered in
            do {
                try withStore { try $0.cancelProfileDeletion(directory: directory, registered: registered) }
                keptRegistration = registered
                return true
            } catch {
                storeError = error
                return false
            }
        } completion: { [self] error in
            guard error == nil, let registered = keptRegistration else {
                state = .blocked(directory, storeError?.localizedDescription ?? error ?? "The profile deletion could not be canceled.")
                return
            }
            for runtime in Launcher.runtime?.windowTree ?? [] where !runtime.isPrivateWindow { runtime.adapter?.refresh() }
            state = .cancellationCompleted(directory, registered: registered)
        }
    }

    private func run(_ preview: ProfileDeletionPreview?) throws {
        if case .running = state { throw CoreError.Store(message: "A profile deletion is already running.") }
        let registered = engine.regularDirectories()
        let intent = try preview.map { PendingProfileDeletion(directory: $0.directory, fallback: $0.fallback) }
            ?? withStore { try $0.resumableProfileDeletion(registered: registered) }
        let directory = intent.directory
        try withStore { store in
            try Self.verifyNames([directory, intent.fallback], store: store)
            guard store.isRegularProfileRegistered(directory: intent.fallback),
                  preview == nil || store.isRegularProfileRegistered(directory: directory)
                    || store.snapshot(windowId: "").deletedElsewhere.contains(where: { $0.directory == directory })
            else { throw CoreError.Store(message: "The profile is unavailable.") }
            if preview == nil, store.pendingProfileDeletion() != intent { try store.resumeProfileDeletion(intent: intent) }
        }
        let needsRegistration = { [self] (profile: String) in
            try SyncProfileDirectory.needsRegistration(profile, in: userData, registered: engine.regularDirectories())
        }
        let deleteTarget = { [self] in
            do {
                guard try preview != nil && needsRegistration(directory) else { return delete(intent, preview: preview) }
                register(directory, for: directory, failure: "Chromium could not open this profile. Try deleting it again.") { [self] in
                    delete(intent, preview: preview, newlyRegistered: true)
                }
            } catch {
                state = .failed(directory, String(describing: error))
            }
        }
        if preview != nil { _ = try needsRegistration(directory) }
        if registered.contains(intent.fallback) {
            deleteTarget()
        } else {
            _ = try needsRegistration(intent.fallback)
            register(intent.fallback, for: directory,
                     failure: "No other profile could be opened. Open a space in another profile, then try again.", then: deleteTarget)
        }
    }

    private func register(_ profile: String, for directory: String, failure: String, then next: @escaping () -> Void) {
        let id = UUID()
        registration = (id, directory)
        state = .running(directory, .preparing)
        openProfile(profile) { [self] handle in
            guard registration?.id == id else { return }
            registration = nil
            guard handle != nil, engine.regularDirectories().contains(profile) else {
                state = .failed(directory, failure)
                return
            }
            next()
        }
    }

    private func delete(_ intent: PendingProfileDeletion, preview: ProfileDeletionPreview?, newlyRegistered: Bool = false) {
        let directory = intent.directory
        var beginError: Error?
        state = .running(directory, .preparing)
        engine.deleteDirectory(directory, fallback: intent.fallback, resume: preview == nil) { [self] in
            do {
                if newlyRegistered {
                    try SyncProfileDirectory.verifyForDeletion(directory, in: userData, allowMissing: false)
                }
                try withStore { store in
                    try Self.verifyNames([directory, intent.fallback], store: store)
                    if let preview { try store.beginProfileDeletion(preview: preview) }
                    guard store.pendingProfileDeletion() == intent else {
                        throw CoreError.Store(message: "The pending profile deletion has changed.")
                    }
                }
                ProfileDeleteFixture.crashIfSelected(.intent, scenario: checkScenario, directory: directory)
                return true
            } catch {
                beginError = error
                return false
            }
        } progress: { [self] phase in
            if phase == .deleting {
                for popup in Launcher.runtime?.windowTree.flatMap(\.popups) ?? [] {
                    if let little = popup.littleWindow, little.profileName == directory { little.profileWillBeDeleted() }
                }
            }
            state = .running(directory, phase)
        } completion: { [self] result, message in
            do {
                if let beginError { throw beginError }
                if result == .blocked {
                    state = .blocked(directory, message ?? "Ararat cannot verify this profile directory.")
                    return
                }
                if let message { throw CoreError.Store(message: message) }
                if result == .cancelled { state = .cancelled(directory); return }
                guard result == .completed else { throw CoreError.Store(message: "Profile deletion failed.") }
                ProfileDeleteFixture.crashIfSelected(.unregistered, scenario: checkScenario, directory: directory)
                let name = try withStore { store in
                    guard store.pendingProfileDeletion() == intent else {
                        throw CoreError.Store(message: "The pending profile deletion has changed.")
                    }
                    return try store.finishProfileDeletion(directory: directory)
                }
                ProfileDeleteFixture.crashIfSelected(.finished, scenario: checkScenario, directory: directory)
                for runtime in Launcher.runtime?.windowTree ?? [] where !runtime.isPrivateWindow { runtime.adapter?.refresh() }
                state = .deleted(directory, name)
            } catch {
                state = .failed(directory, String(describing: error))
            }
        }
    }
}
