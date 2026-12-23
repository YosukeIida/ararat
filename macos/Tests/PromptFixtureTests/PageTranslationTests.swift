import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI
import Foundation
import ObjectiveC.runtime
import Testing
import Translation
import WebKit
@testable import Ararat

@MainActor
struct PageTranslationTests {
    let rows = [PageTranslationText(id: "1", text: "one"), PageTranslationText(id: "2", text: "two")]

    @Test func routesIncrementalResultsAndDropsDuplicates() async throws {
        let page = PageTranslation()
        let id = page.start()
        var output = [String]()
        try await page.batch(rows, generation: id) { _, yield in
            await yield("2", "deux")
            await yield("2", "duplicate")
            await yield("0", "unknown")
            await yield("1", "un")
        } apply: { key, value in
            output.append(key + value)
            return true
        }
        #expect(output == ["2deux", "1un"])
        #expect(page.state == .translated)
    }

    @Test func restoreInvalidatesOutstandingResponses() async {
        let page = PageTranslation()
        let id = page.start()
        var output = [String]()
        await #expect(throws: CancellationError.self) {
            try await page.batch(rows, generation: id) { _, yield in
                await yield("1", "un")
                page.restore()
                await yield("2", "deux")
            } apply: { _, value in output.append(value); return true }
        }
        #expect(output == ["un"])
        #expect(page.state == .original)
    }

    @Test func checksPrivateModelsAndUnsupportedPairs() throws {
        try PageTranslation.check(.installed, privateWindow: true)
        try PageTranslation.check(.supported, privateWindow: false)
        #expect(throws: PageTranslationError.notInstalled) { try PageTranslation.check(.supported, privateWindow: true) }
        #expect(throws: PageTranslationError.unsupported) { try PageTranslation.check(.unsupported, privateWindow: false) }
    }

    @Test func partialFailureCanBeRetriedAndCancelled() async throws {
        let page = PageTranslation()
        let first = page.start()
        do {
            try await page.batch(rows, generation: first) { _, yield in
                await yield("2", "deux")
                throw PageTranslationError.interrupted
            } apply: { _, _ in true }
            Issue.record("Expected the translator failure")
        } catch { page.fail(error, generation: first) }
        #expect(page.state == .failed(.interrupted, partial: true))
        let retry = page.start()
        try await page.batch(rows, generation: retry) { _, yield in
            await yield("2", "deux")
            await yield("1", "un")
        } apply: { _, _ in true }
        #expect(page.state == .translated)
        let cancelled = page.start()
        do {
            try await page.batch(rows, generation: cancelled) { _, _ in throw CocoaError(.userCancelled) }
                apply: { _, _ in true }
        } catch { page.fail(error, generation: cancelled) }
        #expect(page.state == .cancelled)
    }
}

extension PageTranslationTests {
    @Test func readableLanguagesIncludeSecondaryPreferencesAndDistinguishScripts() {
        #expect(Runtime.readableLanguage(.init(identifier: "fr-CA"), preferred: ["en", "fr-FR"]))
        #expect(!Runtime.readableLanguage(.init(identifier: "zh-Hant"), preferred: ["zh-Hans"]))
        #expect(!Runtime.readableLanguage(.init(identifier: "de"), preferred: []))
    }
}

@MainActor
private final class DelayedTranslationTab: NSObject {
    @objc var itemId = "url-row"
    @objc var liveId = "live"
    @objc var url = "http://127.0.0.1:12345/translation"
    @objc var translationSourceLanguage: String? = "en"
    @objc var translationSuppressed = false
    @objc var translationDocument: String? = "first"
    var begin: ((Bool) -> Void)?
    var take: ((String?) -> Void)?
    var restored: [String] = []
    var applied: [String] = []
    var onApply: (() -> Void)?
    var holdApply = false
    var appliedReply: ((Bool) -> Void)?

    @objc(beginTranslation:document:source:completion:)
    func beginTranslation(_ generation: String, document: String, source: String, completion: @escaping (Bool) -> Void) {
        begin = completion
    }

    @objc(takeTranslationBatch:completion:)
    func takeTranslationBatch(_ generation: String, completion: @escaping (String?) -> Void) {
        take = completion
    }

    @objc(applyTranslation:request:text:completion:)
    func applyTranslation(_ generation: String, request: String, text: String, completion: @escaping (Bool) -> Void) {
        applied.append(request)
        onApply?()
        if holdApply { appliedReply = completion } else { completion(true) }
    }

    @objc func restoreTranslation(_ generation: String) { restored.append(generation) }

    var api: any ARTabAPI {
        class_addProtocol(Self.self, objc_getProtocol("ARTabAPI")!)
        return self as! any ARTabAPI
    }
}

extension PageTranslationTests {
    private func waitFor(_ condition: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(2)
        while !condition(), ContinuousClock.now < deadline { try await Task.sleep(for: .milliseconds(5)) }
        try #require(condition())
    }

    @Test(.timeLimit(.minutes(1))) func pageMenuClickTargetsBlankAreaBeforeAndAfterScrolling() async throws {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        let webView = WKWebView(frame: NSRect(x: 0, y: 0, width: 640, height: 400), configuration: configuration)
        webView.loadHTMLString(PromptFixtureServer.translationFixture(language: "vi"), baseURL: nil)
        try await waitFor { webView.title == "translation-ready" && !webView.isLoading }

        let point = TranslationScreenCheck.pageMenuPoint
        let hits = try await webView.callAsyncJavaScript("""
            const target = document.querySelector('#page-menu-target');
            const hitsBlankArea = () => target !== null && document.elementFromPoint(x, y) === target &&
                target.matches(':empty') && !target.isContentEditable &&
                getComputedStyle(target).getPropertyValue('-webkit-user-select') === 'none';
            const before = hitsBlankArea();
            document.querySelector('#below').scrollIntoView();
            return [before, scrollY > 0, hitsBlankArea()];
            """, arguments: ["x": point.x, "y": point.y], contentWorld: .page)
        #expect(hits as? [Bool] == [true, true, true])
    }

    @Test func switchDuringBeginReleasesStartedGeneration() async throws {
        let tab = DelayedTranslationTab(), translation = WindowPageTranslation(), view = NSView()
        var visible = true
        translation.start(tab: tab.api, in: view, source: "fr", target: .init(identifier: "en"),
                          privateWindow: false, fixtureTranslation: true) { visible }
        try await waitFor { tab.begin != nil }
        let generation = translation.progress.generation.uuidString
        visible = false
        tab.begin?(true)
        try await waitFor { translation.progress.state == .cancelled }
        #expect(tab.restored.contains(generation))
    }

    @Test func switchDuringFetchKeepsIDsUntilVisible() async throws {
        let tab = DelayedTranslationTab(), translation = WindowPageTranslation(), view = NSView()
        var visible = true
        translation.start(tab: tab.api, in: view, source: "fr", target: .init(identifier: "en"),
                          privateWindow: false, fixtureTranslation: true) { visible }
        try await waitFor { tab.begin != nil }
        tab.begin?(true)
        try await waitFor { tab.take != nil }
        visible = false
        tab.take?("[{\"id\":\"1\",\"text\":\"a\"}]")
        try await Task.sleep(for: .milliseconds(60))
        #expect(tab.applied.isEmpty)
        visible = true
        tab.onApply = { tab.translationDocument = nil }
        try await waitFor { tab.applied == ["1"] }
    }

    @Test func oldBatchCannotReachReplacementDocumentOrClosedTab() async throws {
        for destination: String? in ["new-document-at-same-url", nil] {
            let tab = DelayedTranslationTab(), translation = WindowPageTranslation(), view = NSView()
            translation.start(tab: tab.api, in: view, source: "fr", target: .init(identifier: "en"),
                              privateWindow: false, fixtureTranslation: true) { true }
            try await waitFor { tab.begin != nil }
            tab.begin?(true)
            try await waitFor { tab.take != nil }
            tab.translationDocument = destination
            tab.take?("[{\"id\":\"old\",\"text\":\"old\"}]")
            try await waitFor { translation.progress.state == .cancelled }
            #expect(tab.applied.isEmpty)
        }
    }

    @Test func closingATabWhileApplyingDropsRemainingResponses() async throws {
        let tab = DelayedTranslationTab(), translation = WindowPageTranslation(), view = NSView()
        tab.holdApply = true
        translation.start(tab: tab.api, in: view, source: "fr", target: .init(identifier: "en"),
                          privateWindow: false, fixtureTranslation: true) { true }
        try await waitFor { tab.begin != nil }
        tab.begin?(true)
        try await waitFor { tab.take != nil }
        tab.take?(#"[{"id":"1","text":"a"},{"id":"2","text":"b"}]"#)
        try await waitFor { tab.appliedReply != nil }
        tab.translationDocument = nil
        tab.holdApply = false
        tab.appliedReply?(false)
        try await waitFor { translation.progress.state == .cancelled }
        #expect(tab.applied == ["1"])
    }
}

@MainActor
private final class TranslationHost: NSObject {
    var tab = DelayedTranslationTab()
    @objc func activeItemId() -> String? { tab.itemId }
    @objc func tabs() -> [Any] { [tab.api] }
    @objc func profileDirectory() -> String { "Default" }
    @objc func isClosing() -> Bool { false }
    @objc func isClosingAll() -> Bool { false }
}

extension PageTranslationTests {
    private func page() -> (Runtime, TranslationHost, SidebarView) {
        _ = NSApplication.shared
        let runtime = Runtime(), host = TranslationHost()
        class_addProtocol(TranslationHost.self, objc_getProtocol("ARWindowHostAPI")!)
        runtime.host = (host as! any ARWindowHostAPI)
        let tab = host.tab
        let row = Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "url-row", title: "Page", url: "https://saved.example/", depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)
        let space = SpaceSnapshot(pinnedCount: 0, todayCount: 1, profileKey: "default", pinnedId: "pinned", todayId: "today", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space", title: "Work", icon: nil, look: nil, pinnedCollapsed: false, favorites: [], pinned: [], today: [row])
        let snapshot = WorkspaceSnapshot(archive: [], shownSpaceId: "space", selectedId: "url-row", spaces: [space])
        let sidebar = SidebarView(snapshot: snapshot)
        sidebar.translatesAutoresizingMaskIntoConstraints = false
        sidebar.widthAnchor.constraint(equalToConstant: 240).isActive = true
        sidebar.heightAnchor.constraint(equalToConstant: 720).isActive = true
        sidebar.layoutSubtreeIfNeeded()
        sidebar.focusedPane = ("url-row", tab.url)
        sidebar.update(snapshot: snapshot)
        sidebar.layoutSubtreeIfNeeded()
        runtime.sidebar = sidebar
        runtime.container = SidebarContainerView(sidebar: sidebar, page: NSView())
        runtime.browserCheckMode = "screen-translation"
        runtime.promptFixturePort = 12345
        runtime.translationScreen = TranslationScreenCheck()
        runtime.translationScreen?.fake = true
        runtime.translationLanguages.preferred = { ["en-JP", "ja-JP"] }
        return (runtime, host, sidebar)
    }

    @Test func readablePageMenuTranslatesAndRestores() async throws {
        let (runtime, host, sidebar) = page()
        let tab = host.tab
        let target = Locale.Language(identifier: "ja-JP")
        runtime.translationLanguages.status = { _, _ in .installed }
        runtime.refreshTranslationOffer()
        #expect(sidebar.pageTranslationItem == nil)
        await runtime.translationOfferTask?.value
        #expect(sidebar.translationButton.isHidden)
        let translate = try #require(sidebar.pageTranslationItem)
        #expect(translate.title == "Translate to " + Runtime.translationLanguageName(target))
        NSApp.sendAction(translate.action!, to: translate.target, from: translate)
        try await waitFor { tab.begin != nil }
        tab.begin?(true)
        try await waitFor { tab.take != nil }
        let first = tab.take
        tab.take = nil
        first?(#"[{"id":"1","text":"one"}]"#)
        try await waitFor { tab.take != nil }
        #expect(tab.applied == ["1"])
        let restore = try #require(sidebar.pageTranslationItem)
        #expect(restore.title == "Show Original")
        NSApp.sendAction(restore.action!, to: restore.target, from: restore)
        tab.take?(nil)
        #expect(tab.restored.count == 1)
        #expect(sidebar.pageTranslationItem?.title == translate.title)
        #expect(sidebar.translationButton.isHidden)
    }

    @Test(arguments: ["en", "es"]) func menuAndCommandUseTheFirstSupportedDifferentLanguage(source: String) async throws {
        let (runtime, host, sidebar) = page()
        host.tab.translationSourceLanguage = source
        runtime.translationLanguages.preferred = { source == "en" ? ["en-JP", "de-DE", "ja-JP", "fr"] : ["de-DE", "ja-JP", "fr"] }
        var checked: [String] = []
        runtime.translationLanguages.status = { _, target in
            checked.append(target.minimalIdentifier)
            return target.languageCode == "ja" || target.languageCode == "fr" ? .installed : .unsupported
        }
        runtime.refreshTranslationOffer()
        await runtime.translationOfferTask?.value
        let japanese = Locale.Language(identifier: "ja-JP")
        #expect(runtime.translationTargets.first == japanese)
        #expect(sidebar.translationButton.isHidden == (source == "en"))
        #expect(sidebar.pageTranslationItem?.title == "Translate to " + Runtime.translationLanguageName(japanese))
        let menuChecks = Array(checked.prefix(2))
        #expect(menuChecks == ["de", "ja"].map { Locale.Language(identifier: $0).minimalIdentifier })
        checked = []
        let window = NSWindow(contentRect: .zero, styleMask: [], backing: .buffered, defer: false)
        let presenter = CommandBarPresenter(parent: window, visible: false, bindings: [], highlight: .clear)
        let api = try #require(runtime.host)
        let command = try #require(runtime.pageTranslationCommand(presenter: presenter, host: api))
        try await waitFor { presenter.controller.translationCommand?.id == "translate_page" }
        #expect(checked == menuChecks)
        command("translate_page")
        try await waitFor { host.tab.begin != nil }
        host.tab.begin?(false)
    }

    @Test func siteRuleOnlyHidesAutomaticOffer() async throws {
        let (runtime, host, sidebar) = page()
        host.tab.translationSourceLanguage = "fr"
        let target = Locale.Language(identifier: "en-JP")
        runtime.translationScreen?.target = target
        for blocked in [false, true, false] {
            host.tab.translationSuppressed = blocked
            runtime.refreshTranslationOffer()
            await runtime.translationOfferTask?.value
            #expect(sidebar.translationButton.isHidden == blocked)
            #expect(sidebar.pageTranslationItem?.title == "Translate to " + Runtime.translationLanguageName(target))
        }
    }

    @Test func unavailablePagesHaveNoTranslationItem() async {
        let (runtime, host, sidebar) = page()
        var checks = 0
        runtime.translationLanguages.status = { _, _ in
            checks += 1
            return .unsupported
        }
        for source in ["en", "und", "", nil] {
            host.tab.translationSourceLanguage = source
            runtime.refreshTranslationOffer()
            await runtime.translationOfferTask?.value
            #expect(sidebar.pageTranslationItem == nil)
        }
        #expect(checks == 1)
        runtime.isPrivateWindow = true
        host.tab.translationSourceLanguage = "en"
        runtime.translationLanguages.status = { _, _ in .supported }
        runtime.refreshTranslationOffer()
        await runtime.translationOfferTask?.value
        #expect(sidebar.pageTranslationItem == nil)
    }

    @Test func pendingLookupCannotSupplyAnotherDocumentOrTab() async throws {
        let (runtime, host, sidebar) = page()
        var reply: CheckedContinuation<LanguageAvailability.Status, Never>?
        runtime.translationLanguages.status = { _, _ in await withCheckedContinuation { reply = $0 } }
        runtime.refreshTranslationOffer()
        let pending = runtime.translationOfferTask
        try await waitFor { reply != nil }
        runtime.refreshTranslationOffer()
        #expect(sidebar.pageTranslationItem == nil)
        host.tab.translationDocument = "next"
        host.tab.translationSourceLanguage = "und"
        runtime.refreshTranslationOffer()
        reply?.resume(returning: .installed)
        await pending?.value
        #expect(sidebar.pageTranslationItem == nil)
        runtime.translationLanguages.status = { _, _ in .installed }
        host.tab.translationSourceLanguage = "en"
        runtime.refreshTranslationOffer()
        await runtime.translationOfferTask?.value
        let previous = try #require(sidebar.pageTranslationItem)
        host.tab = DelayedTranslationTab()
        host.tab.itemId = "other"
        host.tab.liveId = "another"
        host.tab.translationSourceLanguage = "ja"
        runtime.refreshTranslationOffer()
        #expect(sidebar.pageTranslationItem == nil)
        await runtime.translationOfferTask?.value
        let next = try #require(sidebar.pageTranslationItem)
        #expect(next.title != previous.title)
        NSApp.sendAction(previous.action!, to: previous.target, from: previous)
        #expect(runtime.translations.isEmpty)
    }
}

extension PageTranslationTests {
    @Test func returningToTabIgnoresCancelledTranslationLookups() async throws {
        let (runtime, host, sidebar) = page()
        var replies: [CheckedContinuation<LanguageAvailability.Status, Never>] = []
        runtime.translationLanguages.status = { _, _ in await withCheckedContinuation { replies.append($0) } }
        let first = host.tab, second = DelayedTranslationTab()
        second.itemId = "other"
        second.liveId = "another"
        runtime.refreshTranslationOffer()
        let one = runtime.translationOfferTask
        try await waitFor { replies.count == 1 }
        host.tab = second
        runtime.refreshTranslationOffer()
        let two = runtime.translationOfferTask
        try await waitFor { replies.count == 2 }
        host.tab = first
        runtime.refreshTranslationOffer()
        try await waitFor { replies.count == 3 }
        replies[0].resume(returning: .installed)
        replies[1].resume(returning: .installed)
        await one?.value
        await two?.value
        #expect(sidebar.pageTranslationItem == nil && runtime.translationTargets.isEmpty)
        replies[2].resume(returning: .installed)
        await runtime.translationOfferTask?.value
        #expect(sidebar.pageTranslationItem != nil)
    }

    @Test(arguments: ["document", "tab", "source", "blank"]) func pageChangeClearsTranslationOfferAndMenu(change: String) async throws {
        let (runtime, host, sidebar) = page()
        host.tab.translationSourceLanguage = "fr"
        runtime.translationLanguages.status = { _, _ in .installed }
        runtime.refreshTranslationOffer()
        try await waitFor { !runtime.translationTargets.isEmpty }
        #expect(!sidebar.translationButton.isHidden)
        await runtime.translationOfferTask?.value
        let old = try #require(sidebar.pageTranslationItem)
        switch change {
        case "document": host.tab.translationDocument = "next"
        case "source": host.tab.translationSourceLanguage = "de"
        case "blank": host.tab.translationDocument = nil
        default:
            host.tab = DelayedTranslationTab()
            host.tab.itemId = "other"
            host.tab.liveId = "another"
            host.tab.translationSourceLanguage = "de"
        }
        runtime.refreshTranslationOffer()
        #expect(sidebar.translationButton.isHidden)
        #expect(sidebar.pageTranslationItem == nil)
        NSApp.sendAction(old.action!, to: old.target, from: old)
        #expect(runtime.translations.isEmpty)
        runtime.translationOfferTask?.cancel()
        await runtime.translationOfferTask?.value
    }

    @Test func sameTranslationTitleCannotReusePreviousDocumentAction() async throws {
        let (runtime, host, sidebar) = page()
        runtime.translationLanguages.status = { _, _ in .installed }
        runtime.refreshTranslationOffer()
        await runtime.translationOfferTask?.value
        let old = try #require(sidebar.pageTranslationItem)
        host.tab.translationDocument = "next"
        runtime.refreshTranslationOffer()
        await runtime.translationOfferTask?.value
        #expect(sidebar.pageTranslationItem?.title == old.title)
        NSApp.sendAction(old.action!, to: old.target, from: old)
        #expect(runtime.translations.isEmpty)
    }
}
