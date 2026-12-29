import AppKit
import AraratKit

@MainActor
final class LibraryView: NSView, NSSearchFieldDelegate, NSTableViewDataSource, NSTableViewDelegate {
    static let railTileHeight: CGFloat = 80
    static let railTileIconSize: CGFloat = 22
    static let railTileContentGap: CGFloat = 8
    static let railTileGap: CGFloat = 20
    static let railTilePressedBrightness: CGFloat = 0.96
    static let lightSelectedTileFill = NSColor.white
    static let darkSelectedTileFill = NSColor.white.withAlphaComponent(0.13)

    enum Page: String { case archive = "Archive", downloads = "Downloads" }
    private(set) var page = Page.archive
    var onShowDownloads: (() -> Void)?
    var onRestore: ((String) -> Void)?
    var onClearArchive: (() -> Void)?
    var onNewSpace: ((String) -> Void)?
    var onDelete: ((String) -> Void)?
    var onExit: (() -> Void)?
    var onScroll: ((NSEvent, NSScrollView?) -> Bool)?
    private(set) var filteredEntries: [ArchiveEntry] = []
    private enum ListRow: Equatable {
        enum ID: Hashable { case day(Date), entry(String), profile(String) }
        case heading(Date, String), entry(ArchiveEntry), summary(SpacelessArchive)
        var id: ID {
            switch self {
            case .heading(let day, _): return .day(day)
            case .entry(let entry): return .entry(entry.id)
            case .summary(let row): return .profile(row.profile.directory)
            }
        }
        var isHeading: Bool { if case .heading = self { return true }; return false }
    }
    let table = ArchiveTableView()
    private let scroll = LibraryScrollView()
    private let emptyState = ArchiveHeadingView()
    var archiveEmptyStateVisible: Bool {
        page == .archive && filteredEntries.isEmpty && !emptyState.label.isHiddenOrHasHiddenAncestor
            && !emptyState.visibleRect.isEmpty && emptyState.label.stringValue == "No archived tabs"
    }
    private var archiveRows: [ListRow] = []
    private var needsGrouping = true
    private var listRows: [ListRow] = []
    private var tableRows: [ListRow] = []
    private var stackedProfiles = false
    private var entryRows: [Int] = []
    private var renderedDay: Date?
    private var needsReload = true
    private var focusedID: String?
    private var focusedPart = 0
    private(set) var rowCreationCount = 0
    private(set) var headingCreationCount = 0
    private(set) var listRevision = 0
    private let rail = NSView()
    private let search = ArchiveSearchField()
    private let back = SidebarDockButton()
    let clearArchiveButton = SidebarDockButton(title: "Clear Archive…", target: nil, action: nil)
    private let archiveButton = LibraryRailTileButton(title: Page.archive.rawValue, symbol: "archivebox")
    let downloadsButton = LibraryRailTileButton(title: Page.downloads.rawValue, symbol: "arrow.down.to.line")
    let downloadsPage = DownloadsPageView(frame: .zero)
    private let archiveContent = NSView()
    private let now: () -> Date
    private let calendar: Calendar
    private var archive: [ArchiveEntry] = []
    private var spaceless: [SpacelessArchive] = []
    let expiryLabel = NSTextField(wrappingLabelWithString: "")
    private lazy var noExpiry = expiryLabel.heightAnchor.constraint(equalToConstant: 0)
    private weak var sync: WorkspaceSync?
    private let syncObserver = UUID()
    private var expiryGeneration = UUID()
    private var archiveWindow = ""
    private var expiryActive = false
    private var openingArchive = false
    private var removalMessage: String?
    private var warningTimer: Timer?
    var expiryClock = { ProcessInfo.processInfo.systemUptime }
    private var refreshLimit: TimeInterval?
    private(set) var refreshAt: TimeInterval?
    private(set) var refreshTimer: Timer?
    private var clockObserver: (any NSObjectProtocol)?
    private var dayObserver: (any NSObjectProtocol)?

    init(frame: NSRect, now: @escaping () -> Date = Date.init, calendar: Calendar = .autoupdatingCurrent) {
        self.now = now
        self.calendar = calendar
        super.init(frame: frame)
        wantsLayer = true
        layer?.masksToBounds = true
        rail.wantsLayer = true
        clearArchiveButton.target = self
        clearArchiveButton.action = #selector(clearArchive)
        clearArchiveButton.isEnabled = false
        archiveButton.target = self
        archiveButton.action = #selector(showArchive)
        archiveContent.setAccessibilityLabel("Archive")
        archiveContent.setAccessibilityElement(true)
        archiveContent.setAccessibilityRole(.group)
        downloadsButton.target = self
        downloadsButton.action = #selector(showDownloads)
        for button in [archiveButton, downloadsButton] { rail.addSubview(button) }
        let divider = NSView()
        divider.wantsLayer = true
        divider.layer?.backgroundColor = NSColor.separatorColor.cgColor
        divider.setAccessibilityHidden(true)
        let list = archiveContent
        let preferredWidth = list.widthAnchor.constraint(equalToConstant: SidebarMetrics.archiveListWidth)
        preferredWidth.priority = .defaultLow
        search.setPrompt("Search Archived Tabs")
        search.setAccessibilityLabel("Search Archived Tabs")
        search.sendsSearchStringImmediately = true
        search.delegate = self
        search.target = self
        search.action = #selector(rebuild)
        scroll.drawsBackground = false
        scroll.onScroll = { [weak self] event in
            guard let self else { return false }
            return self.onScroll?(event, self.scroll) ?? false
        }
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.contentView.postsBoundsChangedNotifications = true
        table.headerView = nil
        table.style = .plain
        table.floatsGroupRows = false
        table.backgroundColor = .clear
        table.selectionHighlightStyle = .none
        table.intercellSpacing = .zero
        table.rowHeight = SidebarMetrics.archiveRowPitch
        table.usesAutomaticRowHeights = false
        table.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("archive"))
        column.resizingMask = .autoresizingMask
        column.minWidth = 0
        table.addTableColumn(column)
        table.dataSource = self
        table.delegate = self
        table.navigate = { [weak self] event in self?.navigateTable(with: event) ?? false }
        table.didLayout = { [weak self] in self?.restoreVisibleFocus() }
        table.didResize = { [weak self] in
            guard let self else { return }
            let stacked = table.frame.width < 256
            if stackedProfiles != stacked {
                stackedProfiles = stacked
                var profiles = IndexSet()
                for index in tableRows.indices.reversed() {
                    guard case .summary = tableRows[index] else { break }
                    profiles.insert(index)
                }
                if !profiles.isEmpty {
                    NSAnimationContext.runAnimationGroup { context in
                        context.duration = 0
                        table.noteHeightOfRows(withIndexesChanged: profiles)
                    }
                }
            }
        }
        search.tabTarget = { [weak self] in self?.firstFocusTarget() }
        back.previousTarget = { [weak self] in
            guard let self else { return nil }
            return self.clearArchiveButton.isEnabled ? self.clearArchiveButton : self.lastFocusTarget()
        }
        clearArchiveButton.previousTarget = { [weak self] in self?.lastFocusTarget() }
        clearArchiveButton.previousFocus = { [weak self] in
            guard let self else { return }
            if let button = self.summaryButton(at: self.listRows.count - 1) { self.window?.makeFirstResponder(button) }
            else if let entry = self.filteredEntries.last { self.focus(id: entry.id, part: 2) }
            else { self.window?.makeFirstResponder(self.search) }
        }
        back.previousFocus = { [weak self] in
            guard let self else { return }
            if self.clearArchiveButton.isEnabled { self.window?.makeFirstResponder(self.clearArchiveButton) }
            else { self.clearArchiveButton.previousFocus?() }
        }
        table.autoresizingMask = [.width]
        scroll.documentView = table
        expiryLabel.font = .systemFont(ofSize: SidebarMetrics.libraryFontSize)
        expiryLabel.isHidden = true
        expiryLabel.setAccessibilityRole(.staticText)
        expiryLabel.setContentHuggingPriority(.required, for: .vertical)
        expiryLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        emptyState.isHidden = true
        emptyState.label.font = .systemFont(ofSize: SidebarMetrics.libraryFontSize)
        emptyState.label.textColor = .secondaryLabelColor
        emptyState.label.alignment = .center
        back.image = NSImage(systemSymbolName: "arrow.left", accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: SidebarMetrics.archiveIconSize, weight: .regular))
        back.imagePosition = .imageOnly
        back.isBordered = false
        back.toolTip = "Exit Library"
        back.setAccessibilityLabel("Exit Library")
        back.target = self
        back.action = #selector(exitLibrary)
        archiveButton.nextKeyView = downloadsButton
        downloadsButton.nextKeyView = search
        search.nextKeyView = table
        table.nextKeyView = clearArchiveButton
        clearArchiveButton.nextKeyView = back
        back.nextKeyView = archiveButton
        downloadsPage.isHidden = true
        downloadsPage.onExit = { [weak self] in self?.onExit?() }
        downloadsPage.onScroll = { [weak self] event, scroll in self?.onScroll?(event, scroll) ?? false }
        downloadsPage.previousFocus = downloadsButton
        for view in [rail, divider, list, downloadsPage] { addSubview(view) }
        for view in [search, expiryLabel, scroll, back, emptyState, clearArchiveButton] { list.addSubview(view) }
        for view in [rail, divider, list, downloadsPage, archiveButton, downloadsButton, search, expiryLabel, scroll, back, emptyState, clearArchiveButton] { view.translatesAutoresizingMaskIntoConstraints = false }
        NSLayoutConstraint.activate([
            rail.leadingAnchor.constraint(equalTo: leadingAnchor),
            rail.widthAnchor.constraint(equalToConstant: SidebarMetrics.archiveRailContentWidth),
            rail.topAnchor.constraint(equalTo: topAnchor), rail.bottomAnchor.constraint(equalTo: bottomAnchor),
            divider.leadingAnchor.constraint(equalTo: rail.trailingAnchor),
            divider.widthAnchor.constraint(equalToConstant: SidebarMetrics.archiveRailDividerWidth),
            divider.topAnchor.constraint(equalTo: topAnchor), divider.bottomAnchor.constraint(equalTo: bottomAnchor),
            list.leadingAnchor.constraint(equalTo: divider.trailingAnchor), list.trailingAnchor.constraint(equalTo: trailingAnchor),
            list.topAnchor.constraint(equalTo: topAnchor), list.bottomAnchor.constraint(equalTo: bottomAnchor), preferredWidth,
            downloadsPage.leadingAnchor.constraint(equalTo: list.leadingAnchor), downloadsPage.trailingAnchor.constraint(equalTo: list.trailingAnchor),
            downloadsPage.topAnchor.constraint(equalTo: list.topAnchor), downloadsPage.bottomAnchor.constraint(equalTo: list.bottomAnchor),
            archiveButton.leadingAnchor.constraint(equalTo: rail.leadingAnchor, constant: SidebarMetrics.libraryContentInset),
            archiveButton.trailingAnchor.constraint(equalTo: rail.trailingAnchor, constant: -SidebarMetrics.libraryContentInset),
            archiveButton.topAnchor.constraint(equalTo: rail.topAnchor, constant: SidebarMetrics.libraryContentTop),
            archiveButton.heightAnchor.constraint(equalToConstant: Self.railTileHeight),
            downloadsButton.leadingAnchor.constraint(equalTo: archiveButton.leadingAnchor), downloadsButton.trailingAnchor.constraint(equalTo: archiveButton.trailingAnchor),
            downloadsButton.topAnchor.constraint(equalTo: archiveButton.bottomAnchor, constant: Self.railTileGap),
            downloadsButton.heightAnchor.constraint(equalTo: archiveButton.heightAnchor),
            search.leadingAnchor.constraint(equalTo: list.leadingAnchor, constant: SidebarMetrics.libraryContentInset),
            search.trailingAnchor.constraint(equalTo: list.trailingAnchor, constant: -SidebarMetrics.libraryContentInset),
            search.topAnchor.constraint(equalTo: list.topAnchor, constant: SidebarMetrics.libraryContentTop),
            search.heightAnchor.constraint(equalToConstant: SidebarMetrics.archiveSearchHeight),
            scroll.leadingAnchor.constraint(equalTo: list.leadingAnchor, constant: SidebarMetrics.libraryContentInset), scroll.trailingAnchor.constraint(equalTo: list.trailingAnchor, constant: -SidebarMetrics.libraryContentInset),
            expiryLabel.leadingAnchor.constraint(equalTo: search.leadingAnchor),
            expiryLabel.trailingAnchor.constraint(equalTo: search.trailingAnchor),
            expiryLabel.topAnchor.constraint(equalTo: search.bottomAnchor, constant: SidebarMetrics.archiveRowInset),
            noExpiry,
            scroll.topAnchor.constraint(equalTo: expiryLabel.bottomAnchor),
            scroll.bottomAnchor.constraint(equalTo: back.topAnchor, constant: -SidebarMetrics.archiveRowInset),
            emptyState.leadingAnchor.constraint(equalTo: scroll.leadingAnchor),
            emptyState.trailingAnchor.constraint(equalTo: scroll.trailingAnchor),
            emptyState.centerYAnchor.constraint(equalTo: scroll.centerYAnchor),
            emptyState.heightAnchor.constraint(equalToConstant: SidebarMetrics.archiveHeadingHeight),
            clearArchiveButton.trailingAnchor.constraint(equalTo: search.trailingAnchor),
            clearArchiveButton.leadingAnchor.constraint(greaterThanOrEqualTo: back.trailingAnchor),
            clearArchiveButton.centerYAnchor.constraint(equalTo: back.centerYAnchor),
            back.leadingAnchor.constraint(equalTo: search.leadingAnchor),
            back.bottomAnchor.constraint(equalTo: list.bottomAnchor, constant: -SidebarMetrics.libraryFooterInset),
            back.heightAnchor.constraint(equalToConstant: SidebarMetrics.archiveBackHeight),
            back.widthAnchor.constraint(equalToConstant: SidebarMetrics.archiveBackHeight),
        ])
        clockObserver = NotificationCenter.default.addObserver(forName: .NSSystemClockDidChange, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.refreshExpiry() }
        }
        dayObserver = NotificationCenter.default.addObserver(forName: .NSCalendarDayChanged, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.rebuild(); self?.refreshExpiry() }
        }
        NotificationCenter.default.addObserver(self, selector: #selector(refreshRowHover), name: NSView.boundsDidChangeNotification, object: scroll.contentView)
        updateFill()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }
    isolated deinit {
        refreshTimer?.invalidate()
        warningTimer?.invalidate()
        sync?.cancelArchiveRead(id: expiryGeneration)
        sync?.observeArchive(id: syncObserver, nil)
        if let clockObserver { NotificationCenter.default.removeObserver(clockObserver) }
        if let dayObserver { NotificationCenter.default.removeObserver(dayObserver) }
    }
    override var isFlipped: Bool { true }

    func isOverRail(_ event: NSEvent) -> Bool {
        rail.frame.contains(convert(event.locationInWindow, from: nil))
    }

    override func scrollWheel(with event: NSEvent) {
        if onScroll?(event, nil) != true { super.scrollWheel(with: event) }
    }

    override var isHidden: Bool {
        didSet {
            if isHidden && !oldValue {
                focusedID = nil
                focusedPart = 0
                if !search.stringValue.isEmpty { search.stringValue = ""; rebuild() }
            } else if oldValue && !isHidden { reloadIfVisible() }
        }
    }
    func update(archive: [ArchiveEntry], spaceless: [SpacelessArchive] = []) {
        guard self.archive != archive || self.spaceless != spaceless || renderedDay != calendar.startOfDay(for: now()) else { return }
        refreshExpiry()
        self.spaceless = spaceless
        self.archive = archive
        clearArchiveButton.isEnabled = !archive.isEmpty
        needsGrouping = true
        rebuild()
    }
    @objc private func clearArchive() { if clearArchiveButton.isEnabled { onClearArchive?() } }

    func focusSearch() { if page == .downloads { downloadsPage.focusSearch() } else { window?.makeFirstResponder(search) } }
    func setDownloadsModel(_ model: DownloadsModel) { downloadsPage.setModel(model) }
    func refreshDownloads() { downloadsPage.refresh() }
    func setSearchQuery(_ query: String) { search.stringValue = query; rebuild() }
    func controlTextDidChange(_ notification: Notification) { rebuild() }
    func control(_ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        if commandSelector == #selector(NSResponder.insertTab(_:)) {
            if let entry = filteredEntries.first { focus(id: entry.id) } else { window?.makeFirstResponder(firstFocusTarget()) }
            return true
        }
        if commandSelector == #selector(NSResponder.insertBacktab(_:)) { window?.makeFirstResponder(archiveButton); return true }
        if commandSelector == #selector(NSResponder.cancelOperation(_:)) {
            if search.stringValue.isEmpty { onExit?() } else { setSearchQuery("") }
            return true
        }
        return false
    }

    @objc private func rebuild() {
        let previousIndex = focusedID.flatMap { id in filteredEntries.firstIndex { $0.id == id } }
        let query = search.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        func matches(_ text: String) -> Bool { text.range(of: query, options: .caseInsensitive) != nil }
        let today = calendar.startOfDay(for: now())
        if needsGrouping || renderedDay != today {
            let yesterday = calendar.date(byAdding: .day, value: -1, to: today)
            let formatter = DateFormatter()
            formatter.calendar = calendar
            formatter.timeZone = calendar.timeZone
            formatter.locale = calendar.locale ?? .current
            formatter.dateStyle = .medium
            formatter.timeStyle = .none
            archiveRows = []
            var previousDay: Date?
            for entry in archive.sorted(by: {
                $0.lifecycleChangedAt == $1.lifecycleChangedAt
                    ? $0.id.utf8.lexicographicallyPrecedes($1.id.utf8)
                    : $0.lifecycleChangedAt > $1.lifecycleChangedAt
            }) {
                let date = Date(timeIntervalSince1970: Double(entry.lifecycleChangedAt) / 1000)
                let day = calendar.startOfDay(for: date)
                if day != previousDay {
                    archiveRows.append(.heading(day, day == today ? "Today" : day == yesterday ? "Yesterday" : formatter.string(from: date)))
                    previousDay = day
                }
                archiveRows.append(.entry(entry))
            }
            archiveRows.append(contentsOf: spaceless.map(ListRow.summary))
            needsGrouping = false
            renderedDay = today
        }
        listRows = []; entryRows = []; filteredEntries = []
        var heading: ListRow?
        for row in archiveRows {
            switch row {
            case .heading: heading = row
            case .summary(let summary):
                if query.isEmpty || matches(summary.profile.name) || summary.searchTerms.contains(where: matches) { listRows.append(row) }
            case .entry(let entry):
                guard query.isEmpty || matches(entry.title) || matches(entry.url) else { continue }
                if let pending = heading { listRows.append(pending); heading = nil }
                entryRows.append(listRows.count)
                listRows.append(row)
                filteredEntries.append(entry)
            }
        }
        if let previousIndex, !filteredEntries.contains(where: { $0.id == focusedID }) {
            focusedID = filteredEntries.isEmpty ? nil : filteredEntries[min(previousIndex, filteredEntries.count - 1)].id
            focusedPart = 0
        }
        needsReload = true
        reloadIfVisible()
    }

    private func reloadIfVisible() {
        guard !isHidden, needsReload else { return }
        if listRows.isEmpty {
            let hadFocus = (window?.firstResponder as? NSView).map { $0 === table || $0.isDescendant(of: table) } ?? false
            emptyState.label.stringValue = search.stringValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "No archived tabs" : "No matching tabs"
            emptyState.isHidden = false
            scroll.isHidden = true
            if hadFocus { window?.makeFirstResponder(back) }
            needsReload = false
            return
        }
        emptyState.isHidden = true
        scroll.isHidden = false
        guard tableRows != listRows else { needsReload = false; return }
        let hadFocus = (window?.firstResponder as? NSView).map { $0 === table || $0.isDescendant(of: table) } ?? false
        if hadFocus { window?.makeFirstResponder(table) }
        listRevision += 1
        let oldIDs = tableRows.map(\.id), newIDs = listRows.map(\.id)
        let oldSet = Set(oldIDs), newSet = Set(newIDs)
        var removed = IndexSet(oldIDs.indices.filter { !newSet.contains(oldIDs[$0]) })
        var inserted = IndexSet(newIDs.indices.filter { !oldSet.contains(newIDs[$0]) })
        if oldIDs.filter(newSet.contains) != newIDs.filter(oldSet.contains) {
            removed = []; inserted = []
            for change in newIDs.difference(from: oldIDs) {
                switch change {
                case .remove(let index, _, _): removed.insert(index)
                case .insert(let index, _, _): inserted.insert(index)
                }
            }
        }
        tableRows = listRows
        // Why not reloadData: AppKit drops all known views, including its reuse queue.
        NSAnimationContext.beginGrouping()
        NSAnimationContext.current.duration = 0
        table.beginUpdates()
        table.removeRows(at: removed, withAnimation: [])
        table.insertRows(at: inserted, withAnimation: [])
        table.endUpdates()
        NSAnimationContext.endGrouping()
        table.enumerateAvailableRowViews { rowView, index in
            guard self.tableRows.indices.contains(index) else { return }
            rowView.isGroupRowStyle = self.tableRows[index].isHeading
            for view in rowView.subviews { self.configure(view, at: index) }
        }
        needsReload = false
        if hadFocus {
            if let focusedID { focus(id: focusedID, part: focusedPart) } else { window?.makeFirstResponder(back) }
        }
    }

    func numberOfRows(in tableView: NSTableView) -> Int { tableRows.count }
    func tableView(_ tableView: NSTableView, isGroupRow row: Int) -> Bool {
        tableRows[row].isHeading
    }
    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool {
        if case .entry = tableRows[row] { return true }; return false
    }
    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat {
        if stackedProfiles, case .summary = tableRows[row] { return 128 }
        return tableRows[row].isHeading ? SidebarMetrics.archiveHeadingHeight : SidebarMetrics.archiveRowPitch
    }
    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        switch tableRows[row] {
        case .entry(let entry):
            let identifier = NSUserInterfaceItemIdentifier("archive-entry")
            let cell: ArchiveRowView
            if let reused = tableView.makeView(withIdentifier: identifier, owner: self) as? ArchiveRowView { cell = reused }
            else {
                cell = ArchiveRowView(entry: entry, restore: { [weak self] in self?.onRestore?($0) }, delete: { [weak self] in self?.onDelete?($0) })
                cell.identifier = identifier
                cell.moveFocus = { [weak self] cell, delta in self?.moveFocus(from: cell.entry.id, delta: delta) }
                cell.focusChanged = { [weak self, weak cell] part in
                    guard let self, let cell else { return }
                    self.focusedID = cell.entry.id; self.focusedPart = part
                }
                cell.tabTarget = { [weak self, weak cell] backwards in
                    guard let cell else { return nil }; return self?.tabTarget(from: cell.entry.id, backwards: backwards)
                }
                rowCreationCount += 1
            }
            cell.update(entry: entry)
            return cell
        case .summary:
            let identifier = NSUserInterfaceItemIdentifier("archive-profile")
            let cell = tableView.makeView(withIdentifier: identifier, owner: self) as? ArchiveProfileRow ?? ArchiveProfileRow(frame: .zero)
            cell.identifier = identifier
            configure(cell, at: row)
            return cell
        case .heading:
            let identifier = NSUserInterfaceItemIdentifier("archive-heading")
            let cell: ArchiveHeadingView
            if let reused = tableView.makeView(withIdentifier: identifier, owner: self) as? ArchiveHeadingView { cell = reused }
            else { cell = ArchiveHeadingView(); cell.identifier = identifier; headingCreationCount += 1 }
            configure(cell, at: row)
            return cell
        }
    }
    private func configure(_ view: NSView, at row: Int) {
        switch tableRows[row] {
        case .entry(let entry): (view as? ArchiveRowView)?.update(entry: entry)
        case .summary(let summary):
            guard let cell = view as? ArchiveProfileRow else { return }
            cell.update(summary)
            cell.button.target = self
            cell.button.action = #selector(newSpace(_:))
            cell.button.navigate = { [weak self] backwards in
                guard let self else { return }
                let target = self.summaryButton(at: row + (backwards ? -1 : 1))
                if let target { self.window?.makeFirstResponder(target) }
                else if backwards, let entry = self.filteredEntries.last { self.focus(id: entry.id, part: 2) }
                else { self.window?.makeFirstResponder(backwards ? self.search : (self.clearArchiveButton.isEnabled ? self.clearArchiveButton : self.back)) }
            }
        case .heading(_, let title):
            guard let cell = view as? ArchiveHeadingView else { return }
            guard cell.label.stringValue != title else { return }
            cell.label.stringValue = title
            cell.label.identifier = NSUserInterfaceItemIdentifier("archive-day-heading")
        }
    }
    func tableView(_ tableView: NSTableView, didRemove rowView: NSTableRowView, forRow row: Int) {
        if let responder = window?.firstResponder as? NSView, responder.isDescendant(of: rowView) { window?.makeFirstResponder(table) }
    }
    func tableView(_ tableView: NSTableView, didAdd rowView: NSTableRowView, forRow row: Int) { restoreVisibleFocus() }

    private func cell(id: String, scroll: Bool = false) -> ArchiveRowView? {
        guard !isHidden, let index = filteredEntries.firstIndex(where: { $0.id == id }) else { return nil }
        let row = entryRows[index]
        if scroll { table.scrollRowToVisible(row); table.layoutSubtreeIfNeeded() }
        return table.view(atColumn: 0, row: row, makeIfNecessary: true) as? ArchiveRowView
    }

    // MARK: p4checks — the page's own controls

    /// Presses an archive row's restore or delete button, the control the pointer and Tab use.
    func checkPressEntryButton(id: String, restore: Bool) -> Bool {
        guard let cell = cell(id: id, scroll: true) else { return false }
        return cell.checkPressButton(restore: restore)
    }
    /// Presses the page's back arrow, the control that leaves the Library.
    func checkPressBack() -> Bool {
        guard page == .archive else { return downloadsPage.checkPressBack() }
        guard !back.isHidden else { return false }
        back.performClick(nil)
        return true
    }
    private func focus(id: String, part: Int = 0) {
        focusedID = id; focusedPart = part
        if let cell = cell(id: id, scroll: true) { window?.makeFirstResponder(cell.focusTarget(part)) }
    }
    @objc private func newSpace(_ sender: NSButton) {
        let row = table.row(for: sender)
        guard listRows.indices.contains(row), case .summary(let summary) = listRows[row] else { return }
        onNewSpace?(summary.profile.directory)
    }
    private func summaryButton(at row: Int) -> NSButton? {
        guard listRows.indices.contains(row), case .summary = listRows[row] else { return nil }
        return (table.view(atColumn: 0, row: row, makeIfNecessary: true) as? ArchiveProfileRow)?.button
    }
    private func firstFocusTarget() -> NSView? { filteredEntries.first.flatMap { cell(id: $0.id) } ?? summaryButton(at: 0) ?? back }
    private func lastFocusTarget() -> NSView? { summaryButton(at: listRows.count - 1) ?? filteredEntries.last.flatMap { cell(id: $0.id)?.focusTarget(2) } ?? search }
    private func restoreVisibleFocus() {
        guard window?.firstResponder === table, let id = focusedID,
              let index = filteredEntries.firstIndex(where: { $0.id == id }),
              let cell = table.view(atColumn: 0, row: entryRows[index], makeIfNecessary: false) as? ArchiveRowView,
              cell.entry.id == id, cell.visibleRect.height > 0 else { return }
        window?.makeFirstResponder(cell.focusTarget(focusedPart))
    }
    private func moveFocus(from id: String?, delta: Int) {
        guard !filteredEntries.isEmpty else { return }
        let index = id.flatMap { id in filteredEntries.firstIndex { $0.id == id } } ?? (delta > 0 ? -1 : filteredEntries.count)
        focus(id: filteredEntries[min(filteredEntries.count - 1, max(0, index + delta))].id)
    }
    private func tabTarget(from id: String, backwards: Bool) -> NSView? {
        guard let index = filteredEntries.firstIndex(where: { $0.id == id }) else { return nil }
        let next = index + (backwards ? -1 : 1)
        if filteredEntries.indices.contains(next) { return cell(id: filteredEntries[next].id)?.focusTarget(backwards ? 2 : 0) }
        return backwards ? search : (summaryButton(at: entryRows[index] + 1) ?? (clearArchiveButton.isEnabled ? clearArchiveButton : back))
    }
    private func navigateTable(with event: NSEvent) -> Bool {
        switch event.keyCode {
        case 125: moveFocus(from: focusedID, delta: 1)
        case 126: moveFocus(from: focusedID, delta: -1)
        case 48:
            if let focusedID {
                let backwards = event.modifierFlags.contains(.shift)
                let part = focusedPart + (backwards ? -1 : 1)
                if (0...2).contains(part) { focus(id: focusedID, part: part) }
                else { window?.makeFirstResponder(tabTarget(from: focusedID, backwards: backwards)) }
            } else if event.modifierFlags.contains(.shift) { window?.makeFirstResponder(search) }
            else { moveFocus(from: nil, delta: 1) }
        case 123, 124:
            if let focusedID { focus(id: focusedID, part: event.keyCode == 124 ? min(2, focusedPart + 1) : max(0, focusedPart - 1)) }
        default:
            guard [" ", "\r", "\u{3}"].contains(event.charactersIgnoringModifiers ?? ""), let focusedID else { return false }
            if focusedPart == 1 { onDelete?(focusedID) } else { onRestore?(focusedID) }
        }
        return true
    }
    @objc private func refreshRowHover() {
        guard !isHidden else { return }
        table.enumerateAvailableRowViews { row, _ in row.subviews.compactMap { $0 as? ArchiveRowView }.forEach { $0.refreshHover() } }
        restoreVisibleFocus()
    }
    func setOpen(_ open: Bool, sync: WorkspaceSync?, windowID: String) {
        self.sync?.observeArchive(id: syncObserver, nil)
        resetExpiry()
        self.sync = open ? sync : nil
        archiveWindow = windowID
        expiryActive = false
        openingArchive = open && page == .archive
        self.sync?.observeArchive(id: syncObserver) { [weak self] enabled in
            guard let self else { return }
            let wasActive = expiryActive
            expiryActive = enabled
            if !enabled { resetExpiry() }
            else if !wasActive { readExpiry() }
            else { refreshExpiry() }
        }
    }

    private func cancelRefresh() {
        refreshTimer?.invalidate()
        refreshTimer = nil
        refreshAt = nil
        refreshLimit = nil
    }

    func archiveProfileChanged() {
        guard expiryActive, page == .archive else { return }
        resetExpiry(keepingRemoval: true)
        readExpiry()
    }

    private func resetExpiry(keepingRemoval: Bool = false) {
        cancelRefresh()
        sync?.cancelArchiveRead(id: expiryGeneration)
        expiryGeneration = UUID()
        if !keepingRemoval { removalMessage = nil }
        displayExpiry(nil, opening: false)
    }

    private func refreshExpiry() {
        guard expiryActive, page == .archive else { return }
        let now = expiryClock()
        let limit = refreshLimit ?? now + 20
        let deadline = min(now + 2, limit)
        guard deadline != refreshAt else { return }
        refreshLimit = limit
        refreshAt = deadline
        refreshTimer?.invalidate()
        let timer = Timer(timeInterval: max(0, deadline - now), repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.readExpiry() }
        }
        refreshTimer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    private func readExpiry() {
        cancelRefresh()
        guard expiryActive, page == .archive else { return }
        let generation = expiryGeneration
        sync?.readArchiveExpiry(id: generation, window: archiveWindow) { [weak self] expiry in
            guard let self, generation == expiryGeneration, !isHidden, window != nil else { return false }
            let shown = displayExpiry(expiry, opening: openingArchive)
            if expiry != nil { openingArchive = false }
            return shown
        }
    }

    @discardableResult
    func displayExpiry(_ expiry: SyncArchiveExpiry?, opening: Bool) -> Bool {
        warningTimer?.invalidate()
        if let next = expiry?.nextWarningMs {
            let timer = Timer(fire: Date(timeIntervalSince1970: Double(next) / 1000), interval: 0, repeats: false) { [weak self] _ in
                MainActor.assumeIsolated { self?.refreshExpiry() }
            }
            RunLoop.main.add(timer, forMode: .common)
            warningTimer = timer
        }
        if opening, let removed = expiry?.removed, removed > 0 {
            removalMessage = removed == 1 ? "1 tab archived more than a year ago was removed."
                : "\(removed) tabs archived more than a year ago were removed."
        }
        let count = expiry?.withinWeek ?? 0
        let warning = count == 0 ? nil : (count == 1 ? "1 tab will be removed from Archive within 7 days. Restore a tab to keep it."
            : "\(count) tabs will be removed from Archive within 7 days. Restore a tab to keep it.")
        let other = expiry?.otherProfiles ?? 0
        let elsewhere = other == 0 ? nil : (other == 1 ? "1 tab in another profile will be removed from Archive within 7 days. Open or create a space in that profile to restore it."
            : "\(other) tabs in other profiles will be removed from Archive within 7 days. Open or create a space in those profiles to restore them.")
        let text = [warning, elsewhere, removalMessage].compactMap { $0 }.joined(separator: "\n")
        expiryLabel.stringValue = text
        expiryLabel.setAccessibilityLabel(text)
        expiryLabel.isHidden = text.isEmpty
        noExpiry.isActive = text.isEmpty
        return opening && removalMessage != nil
    }

    @objc func showArchive() {
        let changed = page != .archive
        page = .archive; archiveContent.isHidden = false; downloadsPage.isHidden = true
        updateFill()
        downloadsButton.nextKeyView = search
        if changed {
            openingArchive = true
            readExpiry()
        }
        if !isHidden { window?.makeFirstResponder(search) }
    }
    @objc func showDownloads() {
        resetExpiry()
        page = .downloads; archiveContent.isHidden = true; downloadsPage.isHidden = false
        updateFill()
        downloadsButton.nextKeyView = downloadsPage.search
        downloadsPage.focusFirst()
        onShowDownloads?()
    }
    @objc private func exitLibrary() { onExit?() }
    override func viewDidChangeEffectiveAppearance() { super.viewDidChangeEffectiveAppearance(); updateFill() }
    // Why not fill the Library and its rail with window and control backgrounds: those cover the
    // sidebar panel's surface, and the mock's rail is that surface (`B-Library.dc.html:25` tints the
    // whole 310 pt block). The Library replaces the sidebar, so it draws no background of its own.
    private func updateFill() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            let dark = effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            let fill = dark ? Self.darkSelectedTileFill : Self.lightSelectedTileFill
            for (button, selected) in [(archiveButton, page == .archive), (downloadsButton, page == .downloads)] {
                button.setAccessibilityValue(selected ? "selected" : nil)
                button.fillColor = selected ? fill : nil
                button.layer?.shadowColor = NSColor.black.cgColor
                button.layer?.shadowOffset = CGSize(width: 0, height: -SidebarMetrics.rowSelectedShadowY)
                button.layer?.shadowRadius = SidebarMetrics.rowSelectedShadowBlur
                button.layer?.shadowOpacity = selected && !dark ? Float(SidebarMetrics.rowSelectedShadowAlpha) : 0
            }
        }
    }
}

/// A Library rail tile: the icon and label are one group centred in the 80 pt tile, 8 pt apart, as
/// `B-Library.dc.html:25` draws them. Why not `.imageAbove`: AppKit pins the 22 pt image near the
/// tile's top edge and the title near the bottom, which left the group high and 30 pt apart.
final class LibraryRailTileButton: NSButton {
    private static let pressInterval: TimeInterval = 1 / 60
    let iconView = LibraryRailTileIconView()
    let label = NSTextField(labelWithString: "")
    /// The selected fill, or nil while the tile's page is not the shown one.
    var fillColor: NSColor? { didSet { updateAppearance() } }
    private(set) var isPressed = false { didSet { if isPressed != oldValue { updateAppearance() } } }
    private let content = NSStackView()

    init(title: String, symbol: String) {
        super.init(frame: .zero)
        isBordered = false
        self.title = ""
        wantsLayer = true
        layer?.cornerRadius = SidebarMetrics.cornerRadius
        setAccessibilityLabel("\(title) page")
        iconView.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: LibraryView.railTileIconSize, weight: .regular))
        iconView.imageScaling = .scaleProportionallyUpOrDown
        iconView.setAccessibilityHidden(true)
        label.stringValue = title
        label.font = .systemFont(ofSize: SidebarMetrics.libraryFontSize, weight: .semibold)
        // Why not the mock's #1D1D1F: the tile keeps the button title colour the rail used before.
        label.textColor = .controlTextColor
        iconView.contentTintColor = .controlTextColor
        label.setAccessibilityHidden(true)
        content.orientation = .vertical
        content.alignment = .centerX
        content.spacing = LibraryView.railTileContentGap
        content.addArrangedSubview(iconView)
        content.addArrangedSubview(label)
        content.translatesAutoresizingMaskIntoConstraints = false
        addSubview(content)
        NSLayoutConstraint.activate([
            content.centerXAnchor.constraint(equalTo: centerXAnchor),
            content.centerYAnchor.constraint(equalTo: centerYAnchor),
            content.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor),
            content.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            iconView.widthAnchor.constraint(equalToConstant: LibraryView.railTileIconSize),
            iconView.heightAnchor.constraint(equalToConstant: LibraryView.railTileIconSize),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    /// Why not AppKit's own hit testing: the icon and label are subviews now, and a press on them
    /// must still reach the tile's button cell.
    override func hitTest(_ point: NSPoint) -> NSView? {
        super.hitTest(point) == nil ? nil : self
    }

    /// The mock's `.rail-item:active` (`B-Library.dc.html:22`): every sRGB channel of the fill, icon
    /// and label times `LibraryView.railTilePressedBrightness`; alpha is kept.
    static func pressedColor(_ color: NSColor,
                             brightness: CGFloat = LibraryView.railTilePressedBrightness) -> NSColor {
        guard let srgb = color.usingColorSpace(.sRGB) else { return color }
        return NSColor(srgbRed: srgb.redComponent * brightness, green: srgb.greenComponent * brightness,
                       blue: srgb.blueComponent * brightness, alpha: srgb.alphaComponent)
    }

    /// Why not AppKit's highlight callback: the borderless tile's cell decides when to report a
    /// highlight, while the mock's `.rail-item:active` is defined by the pointer being down inside
    /// the tile, and the icon and label are subviews the cell does not draw either way.
    override func mouseDown(with event: NSEvent) {
        setPressed(true)
        let timer = Timer(timeInterval: Self.pressInterval, repeats: true) { [weak self] timer in
            guard let self else { timer.invalidate(); return }
            MainActor.assumeIsolated { self.followPress() }
        }
        RunLoop.main.add(timer, forMode: .eventTracking)
        super.mouseDown(with: event)
        timer.invalidate()
        setPressed(false)
    }

    /// The press ends on release (`mouseDown` clears it) or when the pointer leaves the tile; a
    /// pointer that comes back in dims the tile again, as CSS keeps `:active`.
    private func followPress() {
        guard let window else { return }
        setPressed(bounds.contains(convert(window.mouseLocationOutsideOfEventStream, from: nil)))
    }

    /// The button's pressed state, split from its events so a check can drive it without an event.
    func setPressed(_ pressed: Bool) {
        isPressed = pressed
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateAppearance()
    }

    private func updateAppearance() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            let fill = fillColor.map { isPressed ? Self.pressedColor($0) : $0 }
            layer?.backgroundColor = fill?.cgColor
            let text = isPressed ? Self.pressedColor(.controlTextColor) : .controlTextColor
            label.textColor = text
            iconView.contentTintColor = text
        }
    }
}

/// The tile's icon box is 22 pt square like the mock's SVG. Why not a plain `NSImageView`: its
/// alignment rect drops the image's spare height, so the stacked frame no longer matches the box.
final class LibraryRailTileIconView: NSImageView {
    override var alignmentRectInsets: NSEdgeInsets { NSEdgeInsetsZero }
}

package class SpacePressButton: NSButton {
    var handlesSpace: Bool { true }

    package override func keyDown(with event: NSEvent) {
        guard event.keyCode == 49, handlesSpace,
              event.modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty else {
            return super.keyDown(with: event)
        }
        if isEnabled && !isHiddenOrHasHiddenAncestor && !event.isARepeat { performClick(nil) }
    }
}

class SidebarDockButton: SpacePressButton {
    var previousTarget: (() -> NSView?)?
    var previousFocus: (() -> Void)?
    override func keyDown(with event: NSEvent) {
        guard event.keyCode == 48, event.modifierFlags.intersection([.command, .control, .option]).isEmpty else {
            return super.keyDown(with: event)
        }
        if !event.modifierFlags.contains(.shift) { window?.selectNextKeyView(self) }
        else if let previousFocus { previousFocus() }
        else { window?.selectPreviousKeyView(self) }
    }
    override var previousValidKeyView: NSView? { previousTarget?() ?? super.previousValidKeyView }
    override var alignmentRectInsets: NSEdgeInsets { NSEdgeInsetsZero }
}

class LibrarySearchField: NSSearchField {
    override func draw(_ dirtyRect: NSRect) {
        if effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua {
            let shape = NSBezierPath(roundedRect: bounds.insetBy(dx: 1, dy: (bounds.height - 20) / 2), xRadius: 6, yRadius: 6)
            NSColor(SettingsColor.search).setFill()
            shape.fill()
            NSColor.separatorColor.setStroke()
            shape.stroke()
            cell?.drawInterior(withFrame: bounds, in: self)
        } else {
            super.draw(dirtyRect)
        }
    }
}
private final class ArchiveSearchField: LibrarySearchField {
    var tabTarget: (() -> NSView?)?
    override var nextValidKeyView: NSView? { tabTarget?() ?? super.nextValidKeyView }
    override var alignmentRectInsets: NSEdgeInsets { NSEdgeInsetsZero }
}
final class ArchiveTableView: NSTableView {
    var navigate: ((NSEvent) -> Bool)?
    var didLayout: (() -> Void)?
    var didResize: (() -> Void)?
    override func keyDown(with event: NSEvent) { if navigate?(event) != true { super.keyDown(with: event) } }
    override func layout() { super.layout(); didLayout?() }
    override func setFrameSize(_ newSize: NSSize) { super.setFrameSize(newSize); didResize?() }
}
private final class ArchiveProfileButton: SidebarDockButton {
    var navigate: ((Bool) -> Void)?
    override func keyDown(with event: NSEvent) {
        if event.keyCode == 48 { navigate?(event.modifierFlags.contains(.shift)) }
        else { super.keyDown(with: event) }
    }
    override func becomeFirstResponder() -> Bool {
        scrollToVisible(bounds)
        return super.becomeFirstResponder()
    }
}

private final class ArchiveProfileRow: NSView {
    let button = ArchiveProfileButton(title: "New Space…", target: nil, action: nil)
    private let name = NSTextField(labelWithString: "")
    private let count = NSTextField(labelWithString: "")
    private let hint = NSTextField(wrappingLabelWithString: "To restore tabs, choose New Space… first.")
    private lazy var inline = [
        name.trailingAnchor.constraint(lessThanOrEqualTo: button.leadingAnchor, constant: -SidebarMetrics.archiveRowInset),
        button.bottomAnchor.constraint(equalTo: hint.topAnchor),
    ]
    private lazy var stacked = button.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -4)

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        let tall = newSize.height > SidebarMetrics.archiveRowPitch
        if tall != stacked.isActive {
            if tall { NSLayoutConstraint.deactivate(inline) }
            stacked.isActive = tall
            if !tall { NSLayoutConstraint.activate(inline) }
        }
    }
    override init(frame: NSRect) {
        super.init(frame: frame)
        name.font = .systemFont(ofSize: SidebarMetrics.libraryFontSize)
        name.lineBreakMode = .byTruncatingTail
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        count.font = .systemFont(ofSize: SidebarMetrics.archiveURLSize)
        count.textColor = .secondaryLabelColor
        hint.font = count.font
        hint.setAccessibilityHidden(true)
        name.setAccessibilityHidden(true)
        count.setAccessibilityHidden(true)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        for view in [name, count, hint, button] { view.translatesAutoresizingMaskIntoConstraints = false; addSubview(view) }
        NSLayoutConstraint.activate([
            name.leadingAnchor.constraint(equalTo: leadingAnchor, constant: SidebarMetrics.archiveRowInset),
            name.bottomAnchor.constraint(equalTo: count.topAnchor),
            name.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            count.leadingAnchor.constraint(equalTo: name.leadingAnchor),
            count.centerYAnchor.constraint(equalTo: topAnchor, constant: SidebarMetrics.archiveRowPitch / 2),
            hint.leadingAnchor.constraint(equalTo: name.leadingAnchor),
            hint.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -SidebarMetrics.archiveRowInset),
            hint.topAnchor.constraint(equalTo: count.bottomAnchor),
            button.trailingAnchor.constraint(equalTo: trailingAnchor),
        ] + inline)
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }
    func update(_ summary: SpacelessArchive) {
        name.stringValue = summary.profile.name
        count.stringValue = summary.tabCount == 1 ? "1 archived tab" : "\(summary.tabCount) archived tabs"
        setAccessibilityLabel("\(name.stringValue) has \(count.stringValue). \(hint.stringValue)")
    }
}

private final class ArchiveHeadingView: NSTableCellView {
    let label = NSTextField(labelWithString: "")
    override init(frame: NSRect) {
        super.init(frame: frame)
        label.font = .systemFont(ofSize: SidebarMetrics.libraryFontSize, weight: .semibold)
        addSubview(label)
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }
    override func layout() { super.layout(); label.frame = NSRect(x: 0, y: (bounds.height - SidebarMetrics.archiveHeadingLabelHeight) / 2, width: bounds.width, height: SidebarMetrics.archiveHeadingLabelHeight) }
}
private final class LibraryScrollView: NSScrollView {
    var onScroll: ((NSEvent) -> Bool)?
    override func scrollWheel(with event: NSEvent) {
        if onScroll?(event) != true { super.scrollWheel(with: event) }
    }
}

@MainActor
public func beginArchiveDeleteSheet(_ alert: NSAlert, for window: NSWindow, completion: @escaping (NSApplication.ModalResponse) -> Void) {
    guard let list = (alert.accessoryView as? NSScrollView)?.documentView as? ArchiveConfirmationTextView,
          let clear = alert.buttons.first, let cancel = alert.buttons.last, clear !== cancel else {
        alert.beginSheetModal(for: window, completionHandler: completion)
        return
    }
    list.isSelectable = false
    list.tabMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak list, weak clear, weak cancel] event in
        guard event.keyCode == 48, event.modifierFlags.intersection([.command, .option, .control]).isEmpty,
              let list, let sheet = list.window, event.window === sheet, let clear, let cancel else { return event }
        let stops: [NSView] = NSApp.isFullKeyboardAccessEnabled ? [cancel, clear, list] : [cancel, list]
        guard let index = stops.firstIndex(where: { $0 === sheet.firstResponder }) else { return event }
        let step = event.modifierFlags.contains(.shift) ? -1 : 1
        let target = stops[(index + step + stops.count) % stops.count]
        list.enteringByTab = target === list
        defer { list.enteringByTab = false }
        return sheet.makeFirstResponder(target) ? nil : event
    }
    alert.beginSheetModal(for: window) { response in
        list.stopMonitoringTabs()
        completion(response)
    }
    alert.window.makeFirstResponder(cancel)
    list.isSelectable = true
}

private final class ArchiveConfirmationScrollView: NSScrollView {
    override func updateLayer() {
        super.updateLayer()
        (documentView as? ArchiveConfirmationTextView)?.refreshFocusRing()
    }
}

private final class ArchiveConfirmationTextView: NSTextView {
    var tabMonitor: Any?
    var enteringByTab = false

    isolated deinit { stopMonitoringTabs() }

    func stopMonitoringTabs() {
        if let tabMonitor { NSEvent.removeMonitor(tabMonitor) }
        tabMonitor = nil
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func adjustScroll(_ newVisible: NSRect) -> NSRect {
        if enteringByTab || (window?.firstResponder === self && window?.keyViewSelectionDirection != .directSelection) {
            return visibleRect
        }
        return super.adjustScroll(newVisible)
    }

    override func becomeFirstResponder() -> Bool {
        guard super.becomeFirstResponder() else { return false }
        showFocusRing()
        return true
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshFocusRing()
    }

    @objc func refreshFocusRing(_ notification: Notification? = nil) {
        if window?.firstResponder === self { showFocusRing() }
    }

    private func showFocusRing() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            enclosingScrollView?.layer?.borderColor = NSColor.keyboardFocusIndicatorColor.cgColor
            enclosingScrollView?.layer?.borderWidth = 3
        }
    }

    override func resignFirstResponder() -> Bool {
        guard super.resignFirstResponder() else { return false }
        enclosingScrollView?.layer?.borderWidth = 0
        return true
    }
}

@MainActor
public func clearArchiveList(_ labels: [String]) -> NSScrollView {
    let scroll = ArchiveConfirmationScrollView(frame: NSRect(x: 0, y: 0, width: 330, height: 180))
    scroll.wantsLayer = true
    scroll.hasVerticalScroller = true
    scroll.tile()
    let list = ArchiveConfirmationTextView(frame: NSRect(origin: .zero, size: scroll.contentSize))
    NotificationCenter.default.addObserver(list, selector: #selector(ArchiveConfirmationTextView.refreshFocusRing),
                                           name: NSColor.systemColorsDidChangeNotification, object: nil)
    list.focusRingType = .none
    list.setAccessibilityLabel("Items to clear from Archive")
    list.isEditable = false
    list.isHorizontallyResizable = false
    list.isVerticallyResizable = true
    list.autoresizingMask = [.width]
    list.textContainerInset = NSSize(width: 6, height: 6)
    list.textContainer?.widthTracksTextView = true
    scroll.documentView = list
    list.string = labels.joined(separator: "\n")
    if let manager = list.layoutManager, let container = list.textContainer {
        manager.ensureLayout(for: container)
        let height = ceil(manager.usedRect(for: container).maxY) + 2 * list.textContainerInset.height
        list.setFrameSize(NSSize(width: scroll.contentSize.width, height: max(height, scroll.contentSize.height)))
    }
    list.setSelectedRange(NSRange(location: 0, length: 0))
    scroll.contentView.scroll(to: .zero)
    return scroll
}
