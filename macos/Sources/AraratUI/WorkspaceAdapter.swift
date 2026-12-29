import AppKit
import AraratKit

public final class WorkspaceAdapter: @unchecked Sendable {
    public typealias Completion<T> = @MainActor @Sendable (Result<T, Error>) -> Void
    public typealias Change = (id: String?, snapshot: WorkspaceSnapshot)

    private let report: @MainActor @Sendable (Error) -> Void
    private let session: WorkspaceSession
    private var queue: WorkspaceQueue { session.queue }
    private let windowID: String
    public let isPrivate: Bool
    private let spaceSwitchLock = NSLock()
    private var spaceSwitchGeneration: UInt64 = 0
    @MainActor public var checkSpaceSwitchCompletion: ((String, @escaping () -> Void) -> Void)?
    @MainActor var checkLookCompletion: ((@escaping () -> Void) -> Void)?
    private var store: WorkspaceStore? {
        get { session.store }
        set { session.store = newValue }
    }

    public init(windowID: String, session: WorkspaceSession = WorkspaceSession(), private isPrivate: Bool = false,
                report: @escaping @MainActor @Sendable (Error) -> Void = {
                    FileHandle.standardError.write(Data("workspace adapter: \($0)\n".utf8))
                }) {
        self.report = report
        self.windowID = windowID
        self.session = session
        self.isPrivate = isPrivate
    }

    func enqueue<T: Sendable>(_ operation: @escaping @Sendable () throws -> T, completion: @escaping Completion<T>) {
        queue.async {
            let result = Result(catching: operation)
            self.session.drainHistoryPurges()
            // Why not dispatch main: AppKit's terminateLater loop cannot reenter its drain.
            RunLoop.main.perform(inModes: [.common, .modalPanel]) {
                MainActor.assumeIsolated { completion(result) }
            }
        }
    }

    private func enqueueEdit(_ operation: @escaping @Sendable () throws -> WorkspaceSnapshot, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue(operation) { result in
            // Why not return the edit's snapshot: a newer selection can publish before its run-loop reply.
            completion(result.flatMap { _ in
                Result { try self.queue.sync { try self.opened().snapshot(windowId: self.windowID) } }
            })
        }
    }

    private func enqueueEdit(_ operation: @escaping @Sendable () throws -> WorkspaceSnapshot?, completion: @escaping Completion<WorkspaceSnapshot?>) {
        enqueue(operation) { result in
            completion(result.flatMap { snapshot in
                Result { try snapshot.map { _ in try self.queue.sync { try self.opened().snapshot(windowId: self.windowID) } } }
            })
        }
    }

    public func open(path: String, json: @escaping @Sendable () throws -> String, windowsJSON: @escaping @Sendable () -> String?, keyBindingsJSON: @escaping @Sendable () -> String?, linkRoutingJSON: @escaping @Sendable () -> String?, ownerProfile: Profile? = nil, onImport: @escaping @Sendable (ImportReport) -> Void = { _ in }, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({
            let opened = try WorkspaceStore.open(path: path)
            self.store = opened
            let snapshot = opened.snapshot(windowId: self.windowID)
            guard snapshot.spaces.isEmpty else { return snapshot }
            let imported = try opened.importArcSidebar(windowId: self.windowID, json: json(), windowsJson: windowsJSON(), keyBindingsJson: keyBindingsJSON(), linkRoutingJson: linkRoutingJSON(), ownerProfile: ownerProfile)
            onImport(imported.report)
            return imported.snapshot
        }, completion: completion)
    }

    func prepareArcImport(directory: URL, completion: @escaping Completion<PreparedArcImport>) {
        enqueue({
            guard !self.isPrivate else { throw CoreError.Import(message: "Import requires a regular window.") }
            let files = try ArcImportFiles(directory: directory)
            let preview = try files.preview()
            let store = try self.opened()
            return PreparedArcImport(syncActive: store.replicaActive(), files: files, preview: preview,
                                     existingProfiles: try store.arcFaviconBackfill(sidebar: files.sidebar),
                                     snapshot: store.snapshot(windowId: self.windowID))
        }, completion: completion)
    }

    var workspaceSync: WorkspaceSync? { session.workspaceSync }

    func importArc(files: ArcImportFiles, mode: ArcImportMode, completion: @escaping Completion<ImportResult?>) {
        enqueue({
            guard !self.isPrivate else { throw CoreError.Import(message: "Import requires a regular window.") }
            let store = try self.opened()
            do {
                return try files.apply(to: store, windowID: self.windowID, mode: mode)
            } catch CoreError.Import(let message) {
                throw CoreError.Import(message: "StorableSidebar.json: \(message)")
            } catch CoreError.Store(let message), CoreError.Sync(let message, _) {
                throw CoreError.Store(message: "Ararat could not save the imported changes yet and will retry saving them. \(message)")
            }
        }, completion: completion)
    }

    public func arcFaviconBackfill(directory: URL, completion: @escaping Completion<[ArcFaviconProfile]>) {
        enqueue({
            guard !self.isPrivate else { return [] }
            let store = try self.opened()
            guard !store.snapshot(windowId: self.windowID).spaces.isEmpty else { return [] }
            let sidebar = try String(contentsOf: directory.appendingPathComponent("StorableSidebar.json"), encoding: .utf8)
            return try store.arcFaviconBackfill(sidebar: sidebar)
        }, completion: completion)
    }

    func keepAsNewProfile(_ directory: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueueEdit({ try self.opened().keepAsNewProfile(windowId: self.windowID, directory: directory) },
                completion: completion)
    }

    func renameProfile(_ directory: String, name: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().renameProfile(windowId: self.windowID, directory: directory, name: name) },
                completion: completion)
    }

    // The edits write one op batch each and flush before the
    // fresh routing is returned, so a pane model always sees what a reopen would read.
    public func routing(completion: @escaping Completion<Routing>) {
        enqueue({ try self.opened().routing() }, completion: completion)
    }

    public func route(url: String, completion: @escaping Completion<RoutingDecision>) {
        enqueue({ try self.opened().route(url: url) }, completion: completion)
    }

    // The "Deleted space" menu items read the core's one answer, not a Swift-side compare.
    public func deletedSpaces(completion: @escaping Completion<[DeletedDestination]>) {
        enqueue({ try self.opened().deletedSpaceDestinations() }, completion: completion)
    }

    public func addRule(_ rule: Rule, completion: @escaping Completion<Routing>) {
        enqueue({
            let store = try self.opened()
            _ = try store.addRule(windowId: self.windowID, rule: rule)
            return store.routing()
        }, completion: completion)
    }

    public func editRule(_ rule: Rule, completion: @escaping Completion<Routing>) {
        enqueue({
            let store = try self.opened()
            _ = try store.editRule(windowId: self.windowID, rule: rule)
            return store.routing()
        }, completion: completion)
    }

    public func deleteRule(id: String, completion: @escaping Completion<Routing>) {
        enqueue({
            let store = try self.opened()
            _ = try store.deleteRule(windowId: self.windowID, id: id)
            return store.routing()
        }, completion: completion)
    }

    public func moveRule(id: String, to index: Int, completion: @escaping Completion<Routing>) {
        enqueue({
            let store = try self.opened()
            _ = try store.moveRule(windowId: self.windowID, id: id, index: UInt32(index))
            return store.routing()
        }, completion: completion)
    }

    public func setDefaultDestination(_ destination: Destination, completion: @escaping Completion<Routing>) {
        enqueue({
            let store = try self.opened()
            _ = try store.setDefaultDestination(windowId: self.windowID, destination: destination)
            return store.routing()
        }, completion: completion)
    }

    public func keyBindings(completion: @escaping Completion<[KeyBinding]>) {
        enqueue({ try self.opened().keyBindings() }, completion: completion)
    }

    public func setKeyBinding(command: String, key: KeyCombination?, completion: @escaping Completion<[KeyBinding]>) {
        enqueue({ try self.opened().setKeyBinding(command: command, key: key) }, completion: completion)
    }

    public func resetKeyBinding(command: String, completion: @escaping Completion<[KeyBinding]>) {
        enqueue({ try self.opened().resetKeyBinding(command: command) }, completion: completion)
    }

    public func resetAllKeyBindings(completion: @escaping Completion<[KeyBinding]>) {
        enqueue({ try self.opened().resetAllKeyBindings() }, completion: completion)
    }

    @MainActor public func autoArchive(now: UInt64, completion: @escaping Completion<WorkspaceSnapshot?>) {
        let media = session.mediaItems()
        enqueue({
            let store = try self.opened()
            return (try store.liveAutoArchive(windowId: self.windowID, now: now, media: media), store)
        }) { result in
            completion(result.map { batch, store in
                let pages = store.takeSyncPageChanges()
                if !pages.closed.isEmpty || !pages.selections.isEmpty {
                    self.session.refreshAfterSync(closing: pages.closed, selections: pages.selections)
                }
                if let batch { self.session.closeLiveTargets(batch.targets, report: self.report) }
                return batch?.snapshot
            })
        }
    }

    public func setArchiveAfter(spaceID: String, value: ArchiveAfter, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setArchiveAfter(windowId: self.windowID, spaceId: spaceID, value: value) }, completion: completion)
    }

    public func snapshot(completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().snapshot(windowId: self.windowID) }, completion: completion)
    }

    func folderDragRows(id: String, completion: @escaping Completion<[Row]>) {
        enqueue({ try self.opened().folderDragRows(windowId: self.windowID, folderId: id) }, completion: completion)
    }

    public func move(id: String, container: String, index: Int, openFolder: Bool, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueueEdit({
            let store = try self.opened()
            return try store.moveItem(windowId: self.windowID, id: id, container: container, index: UInt32(index), openFolder: openFolder)
        }, completion: completion)
    }

    public func moveIfLive(id: String, container: String, index: Int, openFolder: Bool, expectedLive: String, completion: @escaping Completion<WorkspaceSnapshot?>) {
        enqueueEdit({
            let store = try self.opened()
            guard store.liveTab(item: id) == expectedLive else { return nil }
            return try store.moveItem(windowId: self.windowID, id: id, container: container, index: UInt32(index), openFolder: openFolder)
        }, completion: completion)
    }

    public func openFolder(id: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueueEdit({ try self.opened().setFolderCollapsed(windowId: self.windowID, id: id, collapsed: false) }, completion: completion)
    }

    public func select(id: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueueEdit({ try self.opened().selectItem(windowId: self.windowID, id: id) }, completion: completion)
    }

    public func createSpace(name: String, selectingProfile directory: String? = nil, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({
            let store = try self.opened()
            let id = UUID().uuidString
            guard let directory else { return try store.createSpace(windowId: self.windowID, name: name, spaceId: id) }
            _ = try store.createSpaceInProfile(windowId: self.windowID, name: name, spaceId: id, directory: directory)
            return try store.showSpaceSelecting(windowId: self.windowID, spaceId: id)
        }, completion: completion)
    }

    func createSpace(name: String, inProfile directory: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({
            try self.opened().createSpaceInProfile(windowId: self.windowID, name: name, spaceId: UUID().uuidString, directory: directory)
        }, completion: completion)
    }

    public func deleteArchive(id: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        deleteArchiveRows({ try $0.deleteArchiveRow(windowId: self.windowID, id: id) }, completion: completion)
    }

    public func previewClearArchive(completion: @escaping Completion<[ClearArchiveItem]>) {
        enqueue({ try self.opened().replicaClearArchivePreview(windowId: self.windowID) }, completion: completion)
    }

    public func clearArchive(items: [ClearArchiveItem], completion: @escaping Completion<WorkspaceSnapshot>) {
        deleteArchiveRows({ try $0.confirmReplicaClearArchive(windowId: self.windowID, items: items) }, completion: completion)
    }

    private func deleteArchiveRows(_ operation: @escaping @Sendable (WorkspaceStore) throws -> WorkspaceSnapshot, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({
            let store = try self.opened()
            return (try operation(store), store)
        }) { result in
            completion(result.map { snapshot, store in
                let pages = store.takeSyncPageChanges()
                if !pages.closed.isEmpty || !pages.selections.isEmpty {
                    self.session.refreshAfterSync(closing: pages.closed, selections: pages.selections)
                }
                return snapshot
            })
        }
    }

    public func archiveLittleWindow(profile: String, url: String, title: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().archiveLittleWindow(windowId: self.windowID, profile: profile, url: url, title: title) }, completion: completion)
    }

    public func restore(id: String, profile: String? = nil, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().restoreItem(windowId: self.windowID, id: id, profile: profile) }, completion: completion)
    }

    public func showSpace(id: String, completion: @escaping Completion<Void>) {
        enqueue({ try self.opened().showSpace(windowId: self.windowID, spaceId: id) }, completion: completion)
    }

    public func showSpaceSelecting(id: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        let generation = spaceSwitchLock.withLock { spaceSwitchGeneration }
        enqueue({
            try self.spaceSwitchLock.withLock {
                guard self.spaceSwitchGeneration == generation else { throw CoreError.Edit(message: "space switch cancelled") }
                return try self.opened().showSpaceSelecting(windowId: self.windowID, spaceId: id)
            }
        }, completion: { result in
            if case .success = result, let check = self.checkSpaceSwitchCompletion { check("space", { completion(result) }) }
            else { completion(result) }
        })
    }

    public func showSpaceSelectingTab(id: String, item: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        let generation = spaceSwitchLock.withLock { spaceSwitchGeneration }
        enqueue({
            try self.spaceSwitchLock.withLock {
                guard self.spaceSwitchGeneration == generation else { throw CoreError.Edit(message: "space switch cancelled") }
                return try self.opened().showSpaceSelectingTab(windowId: self.windowID, spaceId: id, itemId: item)
            }
        }, completion: { result in
            if case .success = result, let check = self.checkSpaceSwitchCompletion { check("tab", { completion(result) }) }
            else { completion(result) }
        })
    }

    public func cancelPendingSpaceSwitches() {
        spaceSwitchLock.withLock { spaceSwitchGeneration &+= 1 }
    }

    /// The command bar's per-open session: the index is built once per open and dropped with it.
    /// A private window's session withholds history rows and marks its results (U23 D7).
    public func commandBarSession(privateWindow: Bool = false, completion: @escaping Completion<CommandBarSession>) {
        enqueue({ try self.opened().commandBarSession(windowId: self.windowID, privateWindow: privateWindow) }, completion: completion)
    }

    /// The ⌃Tab switcher's list of recent tabs relative to the window's shown item.
    public func recentTabs(shownItem: String?, completion: @escaping Completion<(rows: [Suggestion], unloaded: [String: String])>) {
        enqueue({
            let store = try self.opened()
            let rows = store.recentTabs(windowId: self.windowID, shownItem: shownItem)
            var unloaded: [String: String] = [:]
            if !self.isPrivate {
                for row in rows {
                    guard case .tab(let id, _) = row.target, let url = row.url, store.liveTab(item: id) == nil else { continue }
                    unloaded[id] = url
                }
            }
            return (rows, unloaded)
        }, completion: completion)
    }

    public func createTab(url: String, expectedSpace: String? = nil, completion: @escaping Completion<Change>) {
        let generation = spaceSwitchLock.withLock { spaceSwitchGeneration }
        enqueue({ () throws -> Change in
            let store = try self.opened()
            let snapshot: WorkspaceSnapshot
            if let expectedSpace {
                snapshot = try self.spaceSwitchLock.withLock {
                    guard self.spaceSwitchGeneration == generation, store.snapshot(windowId: self.windowID).shownSpaceId == expectedSpace else {
                        throw CancellationError()
                    }
                    let previous = store.selectedItem(windowId: self.windowID)
                    do {
                        return try store.createTab(windowId: self.windowID, url: url)
                    } catch let error as CoreError {
                        // A failed flush leaves the new row selected in memory and its write queued.
                        if error.storeMessage != nil, let row = store.selectedItem(windowId: self.windowID), row != previous {
                            _ = try? self.discardProvisionalTab(row, in: store)
                        }
                        throw error
                    }
                }
            } else {
                snapshot = try store.createTab(windowId: self.windowID, url: url)
            }
            return (snapshot.selectedId, snapshot)
        }) { result in
            completion(result.flatMap { created in
                Result { (created.id, try self.queue.sync { try self.opened().snapshot(windowId: self.windowID) }) }
            })
        }
    }

    public func discardProvisionalTab(id: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.discardProvisionalTab(id, in: self.opened()) }, completion: completion)
    }

    private func discardProvisionalTab(_ id: String, in store: WorkspaceStore) throws -> WorkspaceSnapshot {
        if isPrivate { return try store.closeItem(windowId: windowID, id: id) }
        do {
            _ = try store.closeItem(windowId: windowID, id: id)
        } catch CoreError.Store, CoreError.Sync {
            // Closing changes the in-memory lifecycle before the flush.
        }
        return try store.deleteArchiveItem(windowId: windowID, id: id)
    }

    public func setTabURL(id: String, url: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setTabUrl(windowId: self.windowID, id: id, url: url) }, completion: completion)
    }

    public func close(id: String, completion: @escaping Completion<Change>) {
        enqueue({ (id, try self.opened().closeItem(windowId: self.windowID, id: id)) }, completion: completion)
    }

    public func archive(id: String, completion: @escaping Completion<Change>) {
        enqueue({ (id, try self.opened().archiveItem(windowId: self.windowID, id: id)) }, completion: completion)
    }

    public func archiveToday(spaceID: String, belowItemID: String, completion: @escaping Completion<LiveClearToday>) {
        enqueue({ try self.opened().liveArchiveToday(windowId: self.windowID, spaceId: spaceID, belowItemId: belowItemID) }) { result in
            if case .success(let batch) = result { self.session.closeLiveTargets(batch.targets, report: self.report) }
            completion(result)
        }
    }

    public func undoClearToday(_ batch: ClearTodayUndo, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().undoClearToday(windowId: self.windowID, undo: batch) }, completion: completion)
    }

    public func closeSelected(completion: @escaping Completion<Change>) {
        enqueue({
            let store = try self.opened()
            let before = store.snapshot(windowId: self.windowID)
            guard let id = before.selectedId else { return (nil, before) }
            let rows = before.spaces.flatMap { $0.today + $0.pinned + $0.favorites }
            let item = splitOwner(id, rows: rows)
            let row = rows.first { $0.id == item }
            let space = before.spaces.first { $0.id == before.shownSpaceId }
            let archive = self.isPrivate ? false : (row.flatMap { row in space.map { rowCloseArchives(row, in: $0) } } ?? false)
            return (item, try archive ? store.archiveItem(windowId: self.windowID, id: item) : store.closeItem(windowId: self.windowID, id: item))
        }, completion: completion)
    }

    public func flush(completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({
            let store = try self.opened()
            try store.flush()
            return store.snapshot(windowId: self.windowID)
        }, completion: completion)
    }

    func webStoreExtensions(profile: String) -> [WebStoreExtension] {
        queue.sync { store?.webStoreExtensions(profile: profile) ?? [] }
    }

    public func shutdown(completion: @escaping Completion<Void>) {
        enqueue({
            defer { self.store = nil }
            try self.store?.flush()
        }) { result in
            WorkspaceQueue.drain()
            completion(result)
        }
    }

    private func opened() throws -> WorkspaceStore {
        guard let store else { throw CoreError.Store(message: "workspace is not open") }
        return store
    }
}

extension WorkspaceAdapter {
    @MainActor
    public func setSpaceLook(id: String, look: Look?, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setSpaceLook(windowId: self.windowID, spaceId: id, look: look) }) { result in
            if let hold = self.checkLookCompletion { hold { completion(result) } } else { completion(result) }
        }
    }

    public func renameSpace(id: String, name: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().renameSpace(windowId: self.windowID, spaceId: id, name: name) }, completion: completion)
    }
    public func setSpaceIcon(id: String, icon: String?, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setSpaceIcon(windowId: self.windowID, spaceId: id, icon: icon) }, completion: completion)
    }
    public func moveSpace(id: String, index: Int, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().moveSpace(windowId: self.windowID, spaceId: id, index: UInt32(index)) }, completion: completion)
    }
    public func deleteSpace(id: String, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().liveDeleteSpace(windowId: self.windowID, spaceId: id) }) { result in
            completion(result.map { batch in
                self.session.closeLiveTargets(batch.targets, report: self.report)
                return batch.snapshot
            })
        }
    }
}

public enum SidebarItemEdit: Sendable {
    case duplicate(id: String)
    case createFolder(id: String, container: String, index: Int)
    case rename(id: String, title: String, folder: Bool)
    case setPinnedURL(id: String, url: String)
    case collapse(id: String, collapsed: Bool)
    case deleteFolder(id: String)
    case collapseSection(spaceID: String, collapsed: Bool)
}

extension WorkspaceAdapter {
    func resolvePinnedPageURL(_ text: String, completion: @escaping Completion<String?>) {
        enqueue({
            let session = try self.opened().commandBarSession(windowId: self.windowID, privateWindow: false)
            return Self.pinnedPageURL(text, session: session)
        }, completion: completion)
    }

    static func pinnedPageURL(_ text: String, session: CommandBarSession) -> String? {
        guard case let .openUrl(url)? = session.query(text: text, history: []).rows.first?.target,
              var parts = URLComponents(string: url), let scheme = parts.scheme?.lowercased(),
              scheme != "javascript", scheme != "data" else { return nil }
        if (scheme == "http" || scheme == "https") && parts.path.isEmpty { parts.path = "/" }
        return parts.string
    }

    public func edit(_ edit: SidebarItemEdit, completion: @escaping Completion<WorkspaceSnapshot>) {
        if case let .duplicate(id) = edit {
            enqueue({ try self.opened().duplicateItem(windowId: self.windowID, id: id) }) { result in
                completion(result.flatMap { copy in
                    self.session.duplicateSessionStorage(copy.tabs, window: self.windowID)
                    return Result { try self.queue.sync { try self.opened().snapshot(windowId: self.windowID) } }
                })
            }
            return
        }
        enqueueEdit({
            let store = try self.opened()
            switch edit {
            case let .duplicate(id):
                return try store.duplicateItem(windowId: self.windowID, id: id).snapshot
            case let .createFolder(id, container, index):
                return try store.createFolder(windowId: self.windowID, id: id, name: "Untitled", container: container, index: UInt32(index), wrapping: [])
            case let .rename(id, title, folder):
                if folder { return try store.renameFolder(windowId: self.windowID, id: id, name: title) }
                return try store.renameTab(windowId: self.windowID, id: id, title: title)
            case let .setPinnedURL(id, url):
                return try store.setTabUrl(windowId: self.windowID, id: id, url: url)
            case let .collapse(id, collapsed):
                return try store.setFolderCollapsed(windowId: self.windowID, id: id, collapsed: collapsed)
            case let .deleteFolder(id):
                return try store.deleteFolder(windowId: self.windowID, id: id)
            case let .collapseSection(spaceID, collapsed):
                return try store.setSectionCollapsed(windowId: self.windowID, spaceId: spaceID, collapsed: collapsed)
            }
        }, completion: completion)
    }
}

extension WorkspaceAdapter {
    public func newTabRowShown(completion: @escaping Completion<Bool>) {
        enqueue({ try self.opened().settings().newTabRowShown }, completion: completion)
    }

    // U25b's row switch written from the Appearance pane (U27d): the core record the sidebar
    // reads, so a second window reads the same value back.
    public func setNewTabRowShown(_ shown: Bool, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setNewTabRowShown(windowId: self.windowID, shown: shown) }, completion: completion)
    }

    // U27d: the Appearance pane's Tooltips switch, read back on every open like the row above.
    public func tooltipsShown(completion: @escaping Completion<Bool>) {
        enqueue({ try self.opened().settings().tooltipsShown }, completion: completion)
    }

    public func setTooltipsShown(_ shown: Bool, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setTooltipsShown(windowId: self.windowID, shown: shown) }, completion: completion)
    }

    // U27k D5: the Appearance pane's Theme, the same synced settings record, read on every open
    // so a reopened settings window shows the stored choice.
    public func theme(completion: @escaping Completion<Theme>) {
        enqueue({ try self.opened().settings().theme }, completion: completion)
    }

    public func setTheme(_ value: Theme, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setTheme(windowId: self.windowID, theme: value) }, completion: completion)
    }

    // U27w W1: the Websites pane's eight defaults, the same synced settings record, read on
    // every open so a reopened settings window shows the stored values.
    public func siteDefaults(completion: @escaping Completion<SiteDefaults>) {
        enqueue({ try self.opened().settings().siteDefaults }, completion: completion)
    }

    public func setSiteDefaults(_ value: SiteDefaults, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setSiteDefaults(windowId: self.windowID, defaults: value) }, completion: completion)
    }

    // U27p P2/P3: the Privacy pane's cookie choice, GPC signal and history retention, the same
    // synced settings record, read on every open so a reopened settings window shows the stored
    // values and written once for every window and device.
    public func privacySettings(completion: @escaping Completion<PrivacySettings>) {
        enqueue({ try self.opened().settings().privacy }, completion: completion)
    }

    public func setPrivacySettings(_ value: PrivacySettings, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setPrivacy(windowId: self.windowID, privacy: value) }, completion: completion)
    }

    // P5b: the General pane's When Ararat opens, the same synced settings record, read at the
    // launch site (a window start) and on every open of the pane.
    public func generalWorkspaceSettings(completion: @escaping Completion<WorkspaceSettings>) {
        enqueue({ try self.opened().settings() }, completion: completion)
    }

    public func setWarnBeforeQuitting(_ warn: Bool, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setWarnBeforeQuitting(windowId: self.windowID, warn: warn) }, completion: completion)
    }

    public func setStartupBehavior(_ value: StartupBehavior, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setStartup(windowId: self.windowID, startup: value) }, completion: completion)
    }

    // P5b: the General pane's download folder and ask-each-file switch, a device record (the
    // folder is a path of this Mac, so it is not synced), read on every open and written once.
    public func downloadDevice(completion: @escaping Completion<DownloadDevice>) {
        enqueue({ try self.opened().downloadDevice() }, completion: completion)
    }

    public func setDownloadDevice(_ value: DownloadDevice, completion: @escaping Completion<Void>) {
        enqueue({ try self.opened().setDownloadDevice(device: value) }, completion: completion)
    }

    // U27c: the Spaces pane's Natural / Reversed scroll direction, the same workspace settings
    // record the New Tab row switch rides in. The pane writes it once; every window reads it back.
    public func spaceScrollDirection(completion: @escaping Completion<SpaceScrollDirection>) {
        enqueue({ try self.opened().settings().spaceScrollDirection }, completion: completion)
    }

    public func setSpaceScrollDirection(_ value: SpaceScrollDirection, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setSpaceScrollDirection(windowId: self.windowID, direction: value) }, completion: completion)
    }
}

extension WorkspaceAdapter {
    /// U27h: the profile's most recent space, the Little Window's default destination until
    /// U27i adds the setting.
    public func recentSpace(profile: String, completion: @escaping Completion<String?>) {
        enqueue({
            try self.opened().recentSpaceForProfile(windowId: self.windowID,
                                                    profile: profile == "Default" ? .default : .named(profile))
        }, completion: completion)
    }

    /// U27h D8: the Little Window's frame is a device record, read and written through the
    /// store so a reopen reads what the last close wrote.
    public func littleWindowFrame(completion: @escaping Completion<LittleWindowFrame?>) {
        enqueue({ try self.opened().littleWindowFrame() }, completion: completion)
    }

    public func setLittleWindowFrame(_ frame: LittleWindowFrame?, completion: @escaping Completion<Void> = { _ in }) {
        enqueue({ try self.opened().setLittleWindowFrame(frame: frame) }, completion: completion)
    }

    /// U27i D9: the Open-in destination and close-after are the synced workspace settings; the
    /// pane reads them on open and writes them through this adapter.
    public func littleWindowOpenIn(completion: @escaping Completion<LittleWindowOpenIn>) {
        enqueue({ try self.opened().settings().littleWindowOpenIn }, completion: completion)
    }

    public func setLittleWindowOpenIn(_ value: LittleWindowOpenIn, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setLittleWindowOpenIn(windowId: self.windowID, openIn: value) }, completion: completion)
    }

    public func littleWindowCloseAfter(completion: @escaping Completion<Bool>) {
        enqueue({ try self.opened().settings().littleWindowCloseAfter }, completion: completion)
    }

    public func setLittleWindowCloseAfter(_ value: Bool, completion: @escaping Completion<WorkspaceSnapshot>) {
        enqueue({ try self.opened().setLittleWindowCloseAfter(windowId: self.windowID, closeAfter: value) }, completion: completion)
    }

    /// U27i D8: "Remember its size and place" and the global shortcut are device records, read
    /// beside the frame so a reopen on this Mac reads what the last session wrote.
    public func littleWindowDevice(completion: @escaping Completion<LittleWindowDevice>) {
        enqueue({ try self.opened().littleWindowDevice() }, completion: completion)
    }

    public func setLittleWindowRememberFrame(_ value: Bool, completion: @escaping Completion<Void> = { _ in }) {
        enqueue({ try self.opened().setLittleWindowRememberFrame(remember: value) }, completion: completion)
    }

    public func setLittleWindowHotKey(_ value: LittleWindowHotKey?, completion: @escaping Completion<Void> = { _ in }) {
        enqueue({ try self.opened().setLittleWindowHotKey(key: value) }, completion: completion)
    }
}
