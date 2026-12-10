import Foundation
import Testing
import Translation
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
