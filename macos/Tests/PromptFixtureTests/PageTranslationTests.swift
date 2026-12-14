import AppKit
import AraratEngineAPI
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
