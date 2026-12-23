import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI
import SwiftUI
import Translation

@MainActor
struct TranslationLanguages {
    var preferred: () -> [String] = { Locale.preferredLanguages }
    var status: (Locale.Language, Locale.Language) async -> LanguageAvailability.Status = {
        await LanguageAvailability().status(from: $0, to: $1)
    }

    func defaultTarget(source: Locale.Language, privateWindow: Bool) async -> Locale.Language? {
        for identifier in preferred() {
            guard !Task.isCancelled else { return nil }
            if Runtime.readableLanguage(source, preferred: [identifier]) { continue }
            let target = Locale.Language(identifier: identifier)
            let result = await status(source, target)
            if (try? PageTranslation.check(result, privateWindow: privateWindow)) != nil { return target }
        }
        return nil
    }
}

struct PageTranslationText: Decodable, Equatable {
    let id: String
    let text: String
}

enum PageTranslationError: Error, Equatable {
    case notInstalled, unsupported, invalidBatch, interrupted
}

@MainActor
final class PageTranslation {
    enum State: Equatable {
        case original, preparing, translating, translated, cancelled, failed(PageTranslationError, partial: Bool)
    }

    var onChange: ((State) -> Void)?
    private(set) var state = State.original {
        didSet { if state != oldValue { onChange?(state) } }
    }
    private(set) var generation = UUID()
    private var applied = false

    var canRestore: Bool {
        switch state {
        case .original, .cancelled, .failed: return applied
        case .preparing, .translating, .translated: return true
        }
    }

    func start() -> UUID {
        generation = UUID()
        applied = false
        state = .preparing
        return generation
    }

    func restore() {
        generation = UUID()
        applied = false
        state = .original
    }

    static func check(_ status: LanguageAvailability.Status, privateWindow: Bool) throws {
        switch status {
        case .installed: return
        case .supported where privateWindow: throw PageTranslationError.notInstalled
        case .supported: return
        default: throw PageTranslationError.unsupported
        }
    }

    func fail(_ error: Error, generation id: UUID) {
        guard generation == id else { return }
        if error is CancellationError || (error as NSError).code == NSUserCancelledError &&
            (error as NSError).domain == NSCocoaErrorDomain {
            state = .cancelled
        } else {
            state = .failed(error as? PageTranslationError ?? .interrupted, partial: applied)
        }
    }

    func batch(_ rows: [PageTranslationText], generation id: UUID,
               translate: ([PageTranslationText], (String, String) async -> Void) async throws -> Void,
               apply: @escaping (String, String) async -> Bool) async throws {
        guard generation == id else { throw CancellationError() }
        var pending = Set(rows.map(\.id))
        guard rows.count <= 16, pending.count == rows.count,
              rows.allSatisfy({ !$0.id.isEmpty && $0.id.utf8.count <= 32 && !$0.text.isEmpty && $0.text.utf16.count <= 2048 }) else {
            throw PageTranslationError.invalidBatch
        }
        if !applied { state = .translating }
        try await translate(rows) { key, text in
            guard self.generation == id, !Task.isCancelled, pending.remove(key) != nil else { return }
            let changed = await apply(key, text)
            if self.generation == id && changed { self.applied = true }
        }
        guard generation == id else { throw CancellationError() }
        guard pending.isEmpty else { throw PageTranslationError.interrupted }
        state = applied ? .translated : .translating
    }
}

@MainActor
final class WindowPageTranslation {
    let progress = PageTranslation()
    private var tab: (any ARTabAPI)?
    private var document: String?
    private var view: NSView?
    private var preparation: Task<Void, Never>?

    var isCurrentDocument: Bool { document != nil && tab?.translationDocument == document }

    func restore() {
        preparation?.cancel()
        preparation = nil
        tab?.restoreTranslation(progress.generation.uuidString)
        progress.restore()
        view?.removeFromSuperview()
        view = nil
        tab = nil
        document = nil
    }

    func start(tab: any ARTabAPI, in container: NSView, source: String, target: Locale.Language,
               privateWindow: Bool, fixtureTranslation: Bool = false, visible: @escaping () -> Bool) {
        restore()
        guard let document = tab.translationDocument, !source.isEmpty, visible() else { return }
        self.tab = tab
        self.document = document
        let id = progress.start()
        let language = Locale.Language(identifier: source)
        preparation = Task { [weak self, weak container] in
            guard let self, let container else { return }
            do {
                let status: LanguageAvailability.Status = fixtureTranslation ? .installed : await LanguageAvailability().status(from: language, to: target)
                guard self.progress.generation == id, visible(), tab.translationDocument == document else { throw CancellationError() }
                try PageTranslation.check(status, privateWindow: privateWindow)
                let started = await withCheckedContinuation { continuation in
                    tab.beginTranslation(id.uuidString, document: document, source: source) { continuation.resume(returning: $0) }
                }
                guard started else { throw CancellationError() }
                guard !Task.isCancelled, self.progress.generation == id, visible(), tab.translationDocument == document else {
                    tab.restoreTranslation(id.uuidString)
                    throw CancellationError()
                }
                if fixtureTranslation {
                    await self.run(nil, id: id, source: language, target: target, privateWindow: privateWindow, visible: visible)
                    return
                }
                let content = Color.clear.frame(width: 1, height: 1).accessibilityHidden(true)
                    .translationTask(source: language, target: target) { [weak self] session in
                        await self?.run(session, id: id, source: language, target: target, privateWindow: privateWindow, visible: visible)
                    }
                let view = NSHostingView(rootView: content)
                view.frame = NSRect(x: 0, y: 0, width: 1, height: 1)
                container.addSubview(view)
                self.view = view
            } catch {
                self.progress.fail(error, generation: id)
            }
        }
    }

    private func run(_ session: TranslationSession?, id: UUID, source: Locale.Language, target: Locale.Language,
                     privateWindow: Bool, visible: () -> Bool) async {
        guard let tab, let document else { return }
        func checkDocument() throws {
            try Task.checkCancellation()
            guard progress.generation == id, tab.translationDocument == document else { throw CancellationError() }
        }
        func waitForVisibleTab() async throws {
            try checkDocument()
            while !visible() {
                try await Task.sleep(for: .milliseconds(100))
                try checkDocument()
            }
        }
        do {
            while true {
                try await waitForVisibleTab()
                let json: String? = await withCheckedContinuation { continuation in
                    tab.takeTranslationBatch(id.uuidString) { continuation.resume(returning: $0) }
                }
                guard let json else { throw CancellationError() }
                let rows = try JSONDecoder().decode([PageTranslationText].self, from: Data(json.utf8))
                if rows.isEmpty {
                    try await Task.sleep(for: .milliseconds(500))
                    continue
                }
                repeat {
                    try await waitForVisibleTab()
                    if privateWindow && session != nil {
                        let status = await LanguageAvailability().status(from: source, to: target)
                        try checkDocument()
                        try PageTranslation.check(status, privateWindow: true)
                    }
                } while !visible()
                try await progress.batch(rows, generation: id) { rows, receive in
                    guard let session else {
                        for row in rows { await receive(row.id, "Fixture " + row.text) }
                        return
                    }
                    let requests = rows.map { TranslationSession.Request(sourceText: $0.text, clientIdentifier: $0.id) }
                    for try await response in session.translate(batch: requests) {
                        try Task.checkCancellation()
                        if let key = response.clientIdentifier { await receive(key, response.targetText) }
                    }
                } apply: { key, text in
                    guard tab.translationDocument == document else { return false }
                    return await withCheckedContinuation { continuation in
                        tab.applyTranslation(id.uuidString, request: key, text: text) { continuation.resume(returning: $0) }
                    }
                }
            }
        } catch {
            progress.fail(error, generation: id)
        }
    }
}

extension Runtime {
    func pageTranslationCommand(presenter: CommandBarPresenter, host: any ARWindowHostAPI) -> ((String) -> Void)? {
        guard let active = host.activeItemId(),
              let tab = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == active }),
              let document = tab.translationDocument else { return nil }
        let visible = { [weak self, weak tab, weak host] in
            self?.hasUsableHost == true && host?.activeItemId() == active && tab?.translationDocument == document
        }
        let live = tab.liveId
        if let translation = translations[live], translation.isCurrentDocument, translation.progress.canRestore {
            presenter.controller.translationCommand = ("show_original", "Show Original")
            return { [weak self] command in
                guard command == "show_original", visible() else { return }
                translation.restore()
                self?.translations.removeValue(forKey: live)
            }
        }
        guard let source = tab.translationSourceLanguage, !source.isEmpty, source != "und" else { return nil }
        var destination: Locale.Language?
        Task { [weak self, weak presenter] in
            guard let self else { return }
            destination = await self.translationLanguages.defaultTarget(source: .init(identifier: source), privateWindow: self.isPrivateWindow)
            if destination != nil, visible() { presenter?.controller.translationCommand = ("translate_page", "Translate Page") }
        }
        return { [weak self] command in
            guard command == "translate_page", let self, visible(), let destination, let container = self.container else { return }
            self.beginPageTranslation(tab, container: container, source: source, target: destination, visible: visible)
        }
    }
}

extension Notification.Name {
    static let translationSiteRuleChanged = Notification.Name("AraratTranslationSiteRuleChanged")
}

extension PageTranslation.State {
    var announcement: String {
        switch self {
        case .original: return "Showing original"
        case .preparing: return "Preparing translation"
        case .translating: return "Translating page"
        case .translated: return "Page translated"
        case .cancelled: return "Translation cancelled"
        case .failed(.notInstalled, _): return "Translation languages are not installed"
        case .failed(.unsupported, _): return "Translation unavailable for these languages"
        case .failed(_, true): return "Page partially translated"
        case .failed: return "Translation failed"
        }
    }
}

extension Runtime {
    @objc func translationRulesChanged() {
        refreshTranslationModels()
        settings?.refreshSiteExceptions()
    }

    @objc func refreshTranslationModels() {
        translationOfferKey = []
        refreshTranslationOffer()
    }

    static func readableLanguage(_ source: Locale.Language, preferred: [String]) -> Bool {
        preferred.contains {
            let language = Locale.Language(identifier: $0)
            return source.languageCode == language.languageCode && source.script == language.script
        }
    }

    func beginPageTranslation(_ tab: any ARTabAPI, container: NSView, source: String,
                              target: Locale.Language, visible: @escaping () -> Bool) {
        guard visible() else { return }
        let live = tab.liveId
        let translation = WindowPageTranslation()
        translations[live]?.restore()
        translations[live] = translation
        translation.progress.onChange = { [weak self] state in
            guard let self, visible(), let sidebar = self.sidebar else { return }
            NSAccessibility.post(element: sidebar, notification: .announcementRequested,
                userInfo: [.announcement: state.announcement, .priority: NSAccessibilityPriorityLevel.medium.rawValue])
            self.refreshTranslationOffer()
        }
        translation.start(tab: tab, in: container, source: source, target: target,
                          privateWindow: isPrivateWindow, fixtureTranslation: fixtureTranslation(for: tab)?.fake == true, visible: visible)
    }

    func fixtureTranslation(for tab: any ARTabAPI) -> TranslationScreenCheck? {
        let owner = root ?? self
        guard owner.browserCheckMode == "screen-translation", let port = owner.promptFixturePort,
              let url = URL(string: tab.url), url.scheme == "http", url.host == "127.0.0.1", url.port == Int(port), url.path == "/translation" else { return nil }
        return owner.translationScreen
    }

    func refreshTranslationOffer() {
        guard let sidebar else { return }
        guard hasUsableHost, let host, let active = host.activeItemId(),
              let tab = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == active }),
              let document = tab.translationDocument, let source = tab.translationSourceLanguage,
              !source.isEmpty, source != "und"
        else {
            translationOfferTask?.cancel()
            translationOfferKey = []
            translationTargets = []
            sidebar.showTranslation([], status: nil)
            return
        }
        let language = Locale.Language(identifier: source)
        let offer = !tab.translationSuppressed && !Self.readableLanguage(language, preferred: translationLanguages.preferred())
        let key = [tab.liveId, document, source, host.profileDirectory(), String(offer)]
        if key != translationOfferKey {
            translationOfferTask?.cancel()
            translationOfferKey = key
            translationTargets = []
            let fixture = fixtureTranslation(for: tab)
            translationOfferTask = Task { [weak self] in
                guard let self else { return }
                let first: Locale.Language?
                if let target = fixture?.target {
                    first = target
                } else {
                    first = await self.translationLanguages.defaultTarget(source: language, privateWindow: self.isPrivateWindow)
                }
                guard let first, !Task.isCancelled, self.translationOfferKey == key, tab.translationDocument == document else { return }
                self.translationTargets = [first]
                self.refreshTranslationOffer()
                guard offer, fixture?.target == nil, !Task.isCancelled else { return }
                let supported = await LanguageAvailability().supportedLanguages.sorted {
                    Self.translationLanguageName($0).localizedStandardCompare(Self.translationLanguageName($1)) == .orderedAscending
                }
                var targets = [first]
                for target in self.translationLanguages.preferred().map(Locale.Language.init(identifier:)) + supported {
                    guard !Task.isCancelled else { return }
                    if targets.contains(where: { $0.languageCode == target.languageCode && $0.script == target.script }) { continue }
                    let status = await self.translationLanguages.status(language, target)
                    if (try? PageTranslation.check(status, privateWindow: self.isPrivateWindow)) != nil {
                        targets.append(target)
                    }
                }
                guard !Task.isCancelled, self.translationOfferKey == key, tab.translationDocument == document else { return }
                self.translationTargets = targets
                self.refreshTranslationOffer()
            }
        }
        let visible = { [weak self, weak host, weak tab] in
            self?.hasUsableHost == true && host?.activeItemId() == active && tab?.translationDocument == document
        }
        var actions: [(String, () -> Void)] = translationTargets.map { target in
            ("Translate to " + Self.translationLanguageName(target), { [weak self] in
                guard let self, visible(), let container = self.container else { return }
                self.beginPageTranslation(tab, container: container, source: source, target: target, visible: visible)
            })
        }
        let translation = translations[tab.liveId]
        if translation?.isCurrentDocument == true, translation?.progress.canRestore == true {
            actions.insert(("Show Original", { if visible() { translation?.restore() } }), at: 0)
        }
        if !actions.isEmpty, !isPrivateWindow {
            actions.append(("Never offer for this site", { [weak self] in
                guard visible(), self?.isPrivateWindow == false else { return }
                _ = EngineSiteSettingsHost.shared.setSiteException(profile: host.profileDirectory(), origin: tab.url, kind: "translation", setting: .content("block"))
            }))
        }
        sidebar.showTranslation(actions, status: translation?.progress.state.announcement, offer: offer)
    }

    static func translationLanguageName(_ language: Locale.Language) -> String {
        Locale.current.localizedString(forIdentifier: language.minimalIdentifier) ?? language.minimalIdentifier
    }
}
