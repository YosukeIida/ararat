import AppKit
import AraratEngineAPI
import AraratUI
import SwiftUI
import Translation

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

    private(set) var state = State.original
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
        state = .translating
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

    static func defaultTarget(source: Locale.Language, privateWindow: Bool) async -> Locale.Language? {
        let availability = LanguageAvailability()
        for identifier in Locale.preferredLanguages {
            let target = Locale.Language(identifier: identifier)
            let status = await availability.status(from: source, to: target)
            if (try? PageTranslation.check(status, privateWindow: privateWindow)) != nil { return target }
        }
        return nil
    }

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
               privateWindow: Bool, visible: @escaping () -> Bool) {
        restore()
        guard let document = tab.translationDocument, !source.isEmpty, visible() else { return }
        self.tab = tab
        self.document = document
        let id = progress.start()
        let language = Locale.Language(identifier: source)
        preparation = Task { [weak self, weak container] in
            guard let self, let container else { return }
            do {
                let status = await LanguageAvailability().status(from: language, to: target)
                guard self.progress.generation == id, visible(), tab.translationDocument == document else { throw CancellationError() }
                try PageTranslation.check(status, privateWindow: privateWindow)
                let started = await withCheckedContinuation { continuation in
                    tab.beginTranslation(id.uuidString, document: document, source: source) { continuation.resume(returning: $0) }
                }
                guard self.progress.generation == id, started, visible(), tab.translationDocument == document else { throw CancellationError() }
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

    private func run(_ session: TranslationSession, id: UUID, source: Locale.Language, target: Locale.Language,
                     privateWindow: Bool, visible: () -> Bool) async {
        guard let tab, let document else { return }
        do {
            while progress.generation == id, tab.translationDocument == document {
                try Task.checkCancellation()
                guard visible() else {
                    try await Task.sleep(for: .milliseconds(500))
                    continue
                }
                let json: String? = await withCheckedContinuation { continuation in
                    tab.takeTranslationBatch(id.uuidString) { continuation.resume(returning: $0) }
                }
                guard let json else { throw CancellationError() }
                let rows = try JSONDecoder().decode([PageTranslationText].self, from: Data(json.utf8))
                if rows.isEmpty {
                    try await Task.sleep(for: .milliseconds(500))
                    continue
                }
                if privateWindow {
                    try PageTranslation.check(await LanguageAvailability().status(from: source, to: target), privateWindow: true)
                }
                try await progress.batch(rows, generation: id) { rows, receive in
                    let requests = rows.map { TranslationSession.Request(sourceText: $0.text, clientIdentifier: $0.id) }
                    for try await response in session.translate(batch: requests) {
                        try Task.checkCancellation()
                        if let key = response.clientIdentifier { await receive(key, response.targetText) }
                    }
                } apply: { key, text in
                    await withCheckedContinuation { continuation in
                        tab.applyTranslation(id.uuidString, request: key, text: text) { continuation.resume(returning: $0) }
                    }
                }
            }
            throw CancellationError()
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
            destination = await WindowPageTranslation.defaultTarget(source: .init(identifier: source), privateWindow: self.isPrivateWindow)
            if destination != nil, visible() { presenter?.controller.translationCommand = ("translate_page", "Translate Page") }
        }
        return { [weak self] command in
            guard command == "translate_page", let self, visible(), let destination, let container = self.container else { return }
            let translation = WindowPageTranslation()
            self.translations[live]?.restore()
            self.translations[live] = translation
            translation.start(tab: tab, in: container, source: source, target: destination,
                              privateWindow: self.isPrivateWindow, visible: visible)
        }
    }
}
