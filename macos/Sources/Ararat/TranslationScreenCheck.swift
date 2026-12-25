import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI
import Translation

@MainActor
final class TranslationScreenCheck {
    static let pageMenuPoint = NSPoint(x: 24, y: 24)

    var source = ""
    var target: Locale.Language?
    var fake = false
    var busy = false
    var images: [String: String] = [:]
    var rules: [TranslationSiteRule] = []
    var menuDeadline: ContinuousClock.Instant?
    var observedConditions = Set<String>()
    var waitEvidence: [String: Any] = [:]
    let privateMarker = ProcessInfo.processInfo.environment["ARARAT_TRANSLATION_PRIVATE_MARKER"] ?? UUID().uuidString

    func choosePair() async {
        let availability = LanguageAvailability()
        let supported = await availability.supportedLanguages
        let preferred = Locale.preferredLanguages.map(Locale.Language.init(identifier:))
        let sources = supported.filter { !Runtime.readableLanguage($0, preferred: Locale.preferredLanguages) }
        for from in sources {
            for to in preferred + supported {
                if from.languageCode == to.languageCode && from.script == to.script { continue }
                guard await availability.status(from: from, to: to) == .installed else { continue }
                source = from.minimalIdentifier
                target = to
                return
            }
        }
        source = (sources.first ?? ["fr", "ja", "de", "en", "es"].map(Locale.Language.init(identifier:)).first {
            !Runtime.readableLanguage($0, preferred: Locale.preferredLanguages)
        })?.minimalIdentifier ?? "eo"
        target = preferred.first ?? Locale.Language(identifier: "en")
        fake = true
    }

    func restoreFromPrivateAddressField(_ sidebar: SidebarView) -> Bool {
        guard !sidebar.translationButton.isHidden, sidebar.translationButton.window != nil else { return false }
        var selected = false
        let timer = Timer(timeInterval: 0.1, repeats: true) { timer in
            MainActor.assumeIsolated {
                guard let menu = sidebar.translationMenu else { return }
                timer.invalidate()
                if let index = menu.items.firstIndex(where: { $0.title == "Show Original" }),
                   menu.item(withTitle: "Never offer for this site") == nil {
                    menu.performActionForItem(at: index)
                    selected = true
                }
                menu.cancelTracking()
            }
        }
        RunLoop.main.add(timer, forMode: .eventTracking)
        sidebar.translationButton.performClick(nil)
        timer.invalidate()
        return selected
    }
}

extension Runtime {
    func translationScreenTick(_ host: any ARWindowHostAPI) {
        if translationScreen == nil {
            let check = TranslationScreenCheck()
            translationScreen = check
            Task { await check.choosePair() }
        }
        guard let check = translationScreen, !check.busy, let target = check.target, let port = promptFixturePort else { return }
        let url = "http://127.0.0.1:\(port)/translation?lang=\(check.source)"
        let child = children.first { $0.isPrivateWindow && $0.hasUsableHost }
        let current = browserCheckPhase >= 6 ? child : self
        let pageHost = current?.host
        let tab = (pageHost?.tabs() as? [any ARTabAPI])?.first { $0.itemId == pageHost?.activeItemId() }
        let evidence: [String: Any] = ["screen": "translation", "translator": check.fake ? "fixture" : "Apple installed",
                                       "source": check.source, "target": target.minimalIdentifier,
                                       "images": check.images, "phase": browserCheckPhase,
                                       "page_context_item": linkMenuConfirmedTitle as Any? ?? NSNull(), "page_menu": linkMenuReadout]
        func fail(_ reason: String) {
            finishBrowserCheck(ok: false, values: evidence.merging(["error": reason]) { _, new in new })
        }
        let translateTitle = "Translate to " + Self.translationLanguageName(target)
        func selectPageItem(_ title: String, on tab: any ARTabAPI) {
            check.busy = true
            watchLinkMenu(title: title)
            check.menuDeadline = .now + .seconds(12)
            let point = browserCheckPhase == 2 ? NSPoint(x: 54, y: 38) : TranslationScreenCheck.pageMenuPoint
            sendLinkClick(tab, right: true, command: false, pointFromTop: point)
            browserCheckPhase += 1
            check.busy = false
        }
        if tab?.title == "translation-missed-word" { fail("right-click did not select body text"); return }
        if let deadline = check.menuDeadline {
            if let selected = linkMenuConfirmedTitle {
                let translationItems = linkMenuItems.filter { $0.hasPrefix("Translate to ") || $0 == "Show Original" }
                guard selected == linkMenuTitle, translationItems == [selected] else {
                    fail("unexpected page translation items"); return
                }
                check.menuDeadline = nil
            } else {
                if ContinuousClock.now >= deadline { fail("page context menu action timed out") }
                return
            }
        }
        switch browserCheckPhase {
        case 0:
            guard let row = sliceRows.first, row.url != nil, host.window().isKeyWindow else { return }
            selectCheckSeed(row)
            browserCheckSeedID = row.id
            browserCheckPhase = 1
        case 1:
            guard host.activeItemId() == browserCheckSeedID, tab?.isLoading == false else { return }
            check.rules = EngineSiteSettingsHost.shared.translationSiteRules()
            host.checkNavigate(url, disposition: "current")
            browserCheckPhase = 2
        case 2, 7:
            let sidebar = current?.sidebar
            let conditions = ["title_ready": tab?.title == "translation-ready",
                              "button_visible": sidebar?.translationButton.isHidden == false,
                              "window_key": pageHost?.window().isKeyWindow == true]
            check.observedConditions.formUnion(conditions.compactMap { $0.value ? $0.key : nil })
            check.waitEvidence = ["conditions": conditions, "ever_true": check.observedConditions.sorted(),
                                  "title": tab?.title as Any? ?? NSNull(), "live": tab?.liveId as Any? ?? NSNull(),
                                  "expected_language": check.source,
                                  "source_language": tab?.translationSourceLanguage as Any? ?? NSNull()]
            guard conditions.values.allSatisfy({ $0 }), let tab else { return }
            check.observedConditions.removeAll()
            check.waitEvidence = [:]
            selectPageItem(translateTitle, on: tab)
        case 3, 8:
            guard tab?.title == "translation-drawn", let pageHost, let tab else { return }
            guard let screenshot = promptScreenScreenshot(pageHost.window(), name: "translation-\(browserCheckPhase)") else {
                fail("translated page capture"); return
            }
            check.images["translated-\(browserCheckPhase)"] = screenshot
            pageHost.checkNavigate(tab.url + "#follow", disposition: "current")
            browserCheckPhase += 1
        case 4, 9:
            guard tab?.title == "translation-below", let tab, let sidebar = current?.sidebar else { return }
            if browserCheckPhase == 4 {
                selectPageItem("Show Original", on: tab)
                return
            }
            check.busy = true
            let selected = check.restoreFromPrivateAddressField(sidebar)
            check.busy = false
            guard selected else { fail("restore menu"); return }
            browserCheckPhase += 1
        case 5:
            guard tab?.title == "translation-restored" else { return }
            guard let capture = promptScreenScreenshot(host.window(), name: "translation-original") else { fail("restored page capture"); return }
            check.images["original"] = capture
            host.checkCreateIncognito()
            browserCheckPhase = 6
        case 6:
            guard let child, let pageHost, tab != nil, child.isPrivateWindow, pageHost.isPrivateWindow() else { return }
            pageHost.window().makeKeyAndOrderFront(nil)
            pageHost.checkNavigate(url + "&private=" + check.privateMarker, disposition: "current")
            browserCheckPhase = 7
        case 10:
            guard tab?.title == "translation-restored", let pageHost else { return }
            pageHost.close()
            browserCheckPhase = 11
        case 11:
            guard child == nil else { return }
            let rulesUnchanged = Set(check.rules) == Set(EngineSiteSettingsHost.shared.translationSiteRules())
            finishBrowserCheck(ok: rulesUnchanged, values: evidence.merging(["private_rules_unchanged": rulesUnchanged]) { _, new in new })
        default: break
        }
    }
}
