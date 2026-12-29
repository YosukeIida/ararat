import AppKit
import AraratEngineAPI

public struct WorkspaceQueue: Sendable {
    fileprivate let serial = DispatchQueue(label: "Ararat.workspace")
    private static let jobs = Jobs()

    private final class Job: @unchecked Sendable {
        weak var owner: EngineAdapter?
        var running: EngineAdapter?
        var work: (() -> Void)?

        init(_ owner: EngineAdapter?, _ work: @escaping () -> Void) {
            self.owner = owner
            self.work = work
        }

        func run() {
            running = owner
            work?()
            jobs.finish(self)
        }
    }

    private final class Jobs: @unchecked Sendable {
        let active = DispatchGroup()
        private let lock = NSLock()
        private var finished: [Job] = []

        func finish(_ job: Job) {
            let first = lock.withLock {
                finished.append(job)
                return finished.count == 1
            }
            if first { DispatchQueue.main.async { self.releaseFinished() } }
        }

        func releaseFinished(wait: Bool = false) {
            precondition(Thread.isMainThread)
            while true {
                if wait { active.wait() }
                var batch: [Job] = []
                lock.withLock { swap(&batch, &finished) }
                if batch.isEmpty { return }
                for job in batch {
                    job.work = nil
                    job.running = nil
                }
            }
        }
    }

    public func sync<T>(execute work: () throws -> T) rethrows -> T {
        try serial.sync(execute: work)
    }

    @preconcurrency public func async(execute work: @escaping @Sendable () -> Void) {
        async(owner: nil, execute: work)
    }

    func async(owner: EngineAdapter?, execute work: @escaping () -> Void) {
        submit(Job(owner, work))
    }

    func asyncAfter(deadline: DispatchTime, owner: EngineAdapter, execute work: @escaping () -> Void) {
        let job = Job(owner, work)
        DispatchQueue.main.asyncAfter(deadline: deadline) { submit(job) }
    }

    private func submit(_ job: Job) {
        serial.async(group: Self.jobs.active) { job.run() }
    }

    fileprivate func asyncAfter(deadline: DispatchTime, execute work: @escaping () -> Void) {
        let job = Job(nil, work)
        serial.asyncAfter(deadline: deadline) {
            Self.jobs.active.enter()
            job.run()
            Self.jobs.active.leave()
        }
    }

    package static func drain() { jobs.releaseFinished(wait: true) }
    package func suspend() { serial.suspend() }
    package func resume() { serial.resume() }
}

public final class WorkspaceSession: @unchecked Sendable {
    private final class WeakAdapter {
        weak var value: EngineAdapter?
        init(_ value: EngineAdapter) { self.value = value }
    }
    public let queue = WorkspaceQueue()
    @MainActor lazy var downloadResults = DownloadResults()
    public var store: WorkspaceStore?
    public private(set) var workspaceSync: WorkspaceSync?
    public var purgeHistory: ((String, String, UInt64, @escaping (Bool) -> Void) -> Void)?
    public var finishCrashRecovery: (() -> Void)?
    public var restoringWindows: Set<String> = []

    public func finishedRestoring(window: String) {
        precondition(Thread.isMainThread)
        guard restoringWindows.remove(window) != nil, restoringWindows.isEmpty else { return }
        finishCrashRecovery?()
    }

    private var inFlight: Set<String> = []
    private var completedPurges: [String: String] = [:]
    private var retryScheduled = false
    private var failedPurges: [String: Set<String>] = [:]
    private var dismissedPurges: [String: Set<String>] = [:]
    private var announcedProfiles: Set<String> = []
    public static let historyPurgeChanged = Notification.Name("Ararat.historyPurgeChanged")
    private var adapters: [String: WeakAdapter] = [:]
    private var keyOrder: [String: UInt64] = [:]
    private var keySequence: UInt64 = 0
    private var snapshots: [String: (image: NSImage, time: TimeInterval)] = [:]
    private var snapshotGeneration: [String: UInt64] = [:]
    private var snapshotSerial: UInt64 = 0
    private var snapshotInFlight: Set<String> = []
    private var expectedTransfers: [String: (destination: String, token: UInt64)] = [:]
    private var transferSerial: UInt64 = 0

    private let userData: URL?

    public init(userData: URL? = nil) { self.userData = userData }

    public func openRegularStore(path: String, bundleIdentifier: String? = Bundle.main.bundleIdentifier) throws -> WorkspaceStore {
        if let store { return store }
        let platform = SyncPlatformAdapter(path: path, userData: userData)
        let enableInitialShortcut = bundleIdentifier != "net.iodine2.ararat.preview"
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: enableInitialShortcut, platform: platform)
        connectSync(store, path: path, platform: platform, slot: KeychainSyncCredentials(path: path))
        return store
    }

    func connectSync(_ store: WorkspaceStore, path: String, platform: any SyncPinsSlot, slot: any SyncCredentialSlot) {
        self.store = store
        workspaceSync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, userData: userData) { [weak self] in
            DispatchQueue.main.async {
                let pages = store.takeSyncPageChanges()
                self?.refreshAfterSync(closing: pages.closed, selections: pages.selections)
            }
        }
    }

    @MainActor
    package func refreshAfterSync(closing pages: [String], selections: [String: String] = [:]) {
        for live in pages {
            invalidateSnapshot(live)
            _ = cancelPendingOpen(live)
        }
        let closing = Set(pages)
        let windows = attachedAdapters()
        windows.forEach { $0.refreshAfterSync(closing: closing) }
        retryHistoryPurges()
        guard !selections.isEmpty else { return }
        var claimed = Set<String>()
        for adapter in windows.sorted(by: { $0.isKeyWindow && !$1.isKeyWindow }) {
            if let id = selections[adapter.windowID] {
                adapter.loadSelectionAfterSync(id, claimed: &claimed)
            }
        }
    }

    public func closeLiveTargets(_ targets: [LiveCloseTarget], report: (Error) -> Void) {
        precondition(Thread.isMainThread)
        for target in targets {
            if let tab = self.tab(target.liveId) { tab.close(withCommandId: target.command.id) }
            else if self.cancelPendingOpen(target.liveId) {
                self.queue.async {
                    _ = self.store?.liveWithdraw(commandId: target.liveId)
                    _ = self.store?.liveSettleClose(commandId: target.command.id)
                    self.drainHistoryPurges()
                }
            }
            else {
                // A target the engine no longer has: settle its Close so the row is not
                // left pending for a later restore.
                self.queue.async {
                    _ = self.store?.liveSettleClose(commandId: target.command.id)
                    self.drainHistoryPurges()
                }
                report(CoreError.Live(message: "Cannot find live tab \(target.liveId) to close"))
            }
        }
    }

    func register(_ adapter: EngineAdapter, window: String) {
        precondition(Thread.isMainThread)
        adapters[window] = WeakAdapter(adapter)
    }

    func unregister(_ adapter: EngineAdapter, window: String) {
        precondition(Thread.isMainThread)
        if adapters[window]?.value === adapter { adapters.removeValue(forKey: window) }
        keyOrder.removeValue(forKey: window)
    }

    func attachedAdapters() -> [EngineAdapter] {
        precondition(Thread.isMainThread)
        return adapters.values.compactMap(\.value)
    }

    @MainActor package func duplicateSessionStorage(_ tabs: [DuplicatedTab], window: String) {
        guard let host = adapters[window]?.value?.host, let directory = tabs.first?.directory else { return }
        let rows = queue.sync { store?.sessionStorageRows(directory: directory) ?? [:] }
        for tab in tabs where rows[tab.destination] == tab.url {
            host.duplicateSessionStorage(tab.source, destination: tab.destination, profile: tab.directory,
                                         url: tab.url, stamp: tab.stamp)
        }
    }

    @MainActor public func mediaItems() -> [String] {
        attachedAdapters().flatMap { adapter -> [String] in
            let tabs = adapter.host?.tabs() as? [any ARTabAPI] ?? []
            return tabs.compactMap { tab in
                (tab.audible && !tab.audioMuted) || tab.capturingMedia ? tab.itemId : nil
            }
        }
    }

    func noteKey(window: String) {
        precondition(Thread.isMainThread)
        keySequence &+= 1
        keyOrder[window] = keySequence
    }

    struct Handoff {
        let live: String
        let item: String
        let profile: String
        let target: EngineAdapter
        let activate: Bool
    }

    func handoffs(from source: EngineAdapter) -> [Handoff] {
        precondition(Thread.isMainThread)
        guard let host = source.host else { return [] }
        let tabs = (host.tabs() as? [any ARTabAPI]) ?? []
        var result: [Handoff] = []
        for tab in tabs {
            guard let item = tab.itemId else { continue }
            let profile: String? = queue.sync {
                guard let profile = store?.itemProfile(itemId: item) else { return nil }
                switch profile { case .default: return "Default"; case .named(let name): return name }
            }
            guard let profile else { continue }
            let candidates: [(EngineAdapter, Bool)] = adapters.values.compactMap { entry in
                guard let adapter = entry.value, adapter !== source, let target = adapter.host,
                      !target.isClosing(), !target.isClosingAll(),
                      (target as AnyObject).responds(to: #selector(ARWindowHostAPI.handoffTab(_:activate:))),
                      (target as AnyObject).responds(to: #selector(ARWindowHostAPI.prepareTransferProfile(_:))) else { return nil }
                let shown: (Bool, Bool) = queue.sync {
                    guard let store else { return (false, false) }
                    let snapshot = store.snapshot(windowId: adapter.windowID)
                    guard let selected = snapshot.selectedId,
                          let space = snapshot.spaces.first(where: { $0.id == snapshot.shownSpaceId }),
                          (space.today + space.pinned + space.favorites).contains(where: { $0.id == selected }) else { return (false, false) }
                    if selected == item { return (true, true) }
                    guard let split = store.splitLayout(itemId: selected) else { return (false, false) }
                    func contains(_ pane: SplitPane) -> Bool { pane.id == item || pane.children.contains(where: contains) }
                    return (contains(split), false)
                }
                return shown.0 ? (adapter, shown.1) : nil
            }
            let sorted = candidates.sorted { left, right in
                func isKey(_ adapter: EngineAdapter) -> Bool {
                    guard let host = adapter.host, (host as AnyObject).responds(to: #selector(ARWindowHostAPI.window)) else { return false }
                    return host.window().isKeyWindow
                }
                let leftKey = isKey(left.0), rightKey = isKey(right.0)
                if leftKey != rightKey { return leftKey }
                let leftOrder = keyOrder[left.0.windowID, default: 0], rightOrder = keyOrder[right.0.windowID, default: 0]
                if leftOrder != rightOrder { return leftOrder > rightOrder }
                return left.0.windowID < right.0.windowID
            }
            if let chosen = sorted.first { result.append(Handoff(live: tab.liveId, item: item, profile: profile, target: chosen.0, activate: chosen.1)) }
        }
        return result.sorted { $0.live < $1.live }
    }

    func tab(_ id: String) -> (any ARTabAPI)? {
        precondition(Thread.isMainThread)
        for adapter in adapters.values {
            if let tab = adapter.value?.tab(id) { return tab }
        }
        return nil
    }

    func cancelPendingOpen(_ id: String) -> Bool {
        precondition(Thread.isMainThread)
        return adapters.values.contains { $0.value?.cancelPendingOpen(id) == true }
    }

    func snapshot(_ live: String) -> NSImage? {
        precondition(Thread.isMainThread)
        guard let cached = snapshots[live], Date.timeIntervalSinceReferenceDate - cached.time <= 15 else {
            snapshots.removeValue(forKey: live)
            return nil
        }
        return cached.image
    }

    func invalidateSnapshot(_ live: String) {
        precondition(Thread.isMainThread)
        snapshotGeneration.removeValue(forKey: live)
        snapshots.removeValue(forKey: live)
        snapshotInFlight.remove(live)
    }

    func beginTransfer(_ live: String, destination: String) {
        precondition(Thread.isMainThread)
        snapshotGeneration.removeValue(forKey: live)
        snapshotInFlight.remove(live)
        transferSerial &+= 1
        let token = transferSerial
        expectedTransfers[live] = (destination, token)
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(35)) { [weak self] in
            guard let self, self.expectedTransfers[live]?.token == token else { return }
            self.expectedTransfers.removeValue(forKey: live)
            self.invalidateSnapshot(live)
        }
    }

    func noteTransfer(_ live: String, destination: String) {
        precondition(Thread.isMainThread)
        if expectedTransfers[live]?.destination == destination { expectedTransfers.removeValue(forKey: live); return }
        invalidateSnapshot(live)
        expectedTransfers.removeValue(forKey: live)
    }

    func cancelTransfer(_ live: String, destination: String) {
        precondition(Thread.isMainThread)
        guard expectedTransfers[live]?.destination == destination else { return }
        expectedTransfers.removeValue(forKey: live)
        invalidateSnapshot(live)
    }

    func captureSnapshot(_ tab: any ARTabAPI, item: String) {
        precondition(Thread.isMainThread)
        let live = tab.liveId
        guard snapshot(live) == nil, (tab as AnyObject).responds(to: #selector(ARTabAPI.captureSnapshot(_:))),
              snapshotInFlight.insert(live).inserted else { return }
        snapshotSerial &+= 1
        let generation = snapshotSerial
        snapshotGeneration[live] = generation
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(1)) { [weak self] in
            guard let self, self.snapshotGeneration[live] == generation,
                  self.snapshotInFlight.contains(live) else { return }
            self.invalidateSnapshot(live)
        }
        tab.captureSnapshot { [weak self] image in
            DispatchQueue.main.async {
                guard let self, self.snapshotGeneration[live] == generation else { return }
                self.snapshotGeneration.removeValue(forKey: live)
                self.snapshotInFlight.remove(live)
                guard let image, self.queue.sync(execute: { self.store?.liveTab(item: item) == live }) else { return }
                if self.snapshots.count >= 16, let oldest = self.snapshots.min(by: { $0.value.time < $1.value.time })?.key {
                    self.snapshots.removeValue(forKey: oldest)
                }
                self.snapshots[live] = (image, Date.timeIntervalSinceReferenceDate)
                for adapter in self.adapters.values { adapter.value?.refresh() }
            }
        }
    }

    public func drainHistoryPurges() {
        dispatchPrecondition(condition: .onQueue(queue.serial))
        do {
            guard let store else { return }
            let pending = try store.pendingHistoryPurges().filter { inFlight.insert($0.id).inserted }
            if !pending.isEmpty { DispatchQueue.main.async { self.submitHistoryPurges(pending[...]) } }
        } catch {
            FileHandle.standardError.write(Data("ararat-history: purge-list-failed \(error)\n".utf8))
            scheduleHistoryRetry()
        }
    }

    @MainActor
    private func submitHistoryPurges(_ pending: ArraySlice<HistoryPurge>) {
        for purge in pending.prefix(64) { submitHistoryPurge(purge) }
        if pending.count > 64 {
            DispatchQueue.main.async { self.submitHistoryPurges(pending.dropFirst(64)) }
        }
    }

    public func submitHistoryPurge(_ purge: HistoryPurge) {
        precondition(Thread.isMainThread)
        let directory: String
        switch purge.profile { case .default: directory = "Default"; case .named(let name): directory = name }
        guard let purgeHistory else {
            queue.async {
                self.inFlight.remove(purge.id)
                self.scheduleHistoryRetry()
            }
            return
        }
        purgeHistory(directory, purge.item, purge.changedAt) { ok in
            self.queue.async {
                guard ok else {
                    self.inFlight.remove(purge.id)
                    FileHandle.standardError.write(Data("ararat-history: purge-failed id=\(purge.id) item=\(purge.item)\n".utf8))
                    self.setHistoryPurgeFailed(true, id: purge.id, profile: directory)
                    self.scheduleHistoryRetry()
                    return
                }
                if self.completedPurges.isEmpty {
                    self.queue.asyncAfter(deadline: .now() + .milliseconds(10)) { self.acknowledgeCompletedPurges() }
                }
                self.completedPurges[purge.id] = directory
            }
        }
    }

    private func acknowledgeCompletedPurges() {
        let batch = completedPurges
        completedPurges = [:]
        inFlight.subtract(batch.keys)
        do {
            try store?.acknowledgeHistoryPurges(ids: Array(batch.keys))
            for (id, profile) in batch { setHistoryPurgeFailed(false, id: id, profile: profile) }
        } catch {
            FileHandle.standardError.write(Data("ararat-history: purge-ack-failed count=\(batch.count) \(error)\n".utf8))
            for (id, profile) in batch { failedPurges[profile, default: []].insert(id) }
            for profile in Set(batch.values) { notifyHistoryFailure(profile: profile) }
            scheduleHistoryRetry()
        }
    }

    private func setHistoryPurgeFailed(_ failed: Bool, id: String, profile: String) {
        if failed { failedPurges[profile, default: []].insert(id) }
        else {
            guard failedPurges[profile]?.remove(id) != nil else { return }
            dismissedPurges[profile]?.remove(id)
        }
        notifyHistoryFailure(profile: profile)
    }

    private func notifyHistoryFailure(profile: String) {
        let visible = historyFailureVisible(profile: profile)
        if !visible { announcedProfiles.remove(profile) }
        DispatchQueue.main.async {
            NotificationCenter.default.post(name: Self.historyPurgeChanged, object: self, userInfo: ["profile": profile, "visible": visible])
        }
    }

    public func dismissHistoryPurgeFailure(profile: String) {
        queue.async {
            // Why not forget the failures: retries of dismissed ids must stay silent until a new id fails.
            self.dismissedPurges[profile] = self.failedPurges[profile]
            self.announcedProfiles.remove(profile)
            DispatchQueue.main.async {
                NotificationCenter.default.post(name: Self.historyPurgeChanged, object: self, userInfo: ["profile": profile, "visible": false])
            }
        }
    }

    public func historyPurgeFailed(profile: String) -> Bool {
        queue.sync { historyFailureVisible(profile: profile) }
    }

    private func historyFailureVisible(profile: String) -> Bool {
        !(failedPurges[profile, default: []].subtracting(dismissedPurges[profile, default: []])).isEmpty
    }

    public func claimHistoryFailureAnnouncement(profile: String) -> Bool {
        queue.sync { historyFailureVisible(profile: profile) && announcedProfiles.insert(profile).inserted }
    }

    public func retryHistoryPurges() { queue.async { self.drainHistoryPurges() } }

    private func scheduleHistoryRetry() {
        guard !retryScheduled else { return }
        retryScheduled = true
        queue.asyncAfter(deadline: .now() + 30) {
            self.retryScheduled = false
            self.drainHistoryPurges()
        }
    }
}
