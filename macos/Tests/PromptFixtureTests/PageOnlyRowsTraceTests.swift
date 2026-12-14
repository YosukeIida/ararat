import AraratEngineAPI
import Foundation
import ObjectiveC.runtime
import Testing
@testable import Ararat

@MainActor private final class PageOnlyBaselineTab: NSObject {
    @objc dynamic var itemId: String?
    @objc dynamic var liveId = "live"
    @objc dynamic var url = "https://example.test/new"
    @objc dynamic var title = "New"
    @objc dynamic var isLoading = false
    @objc dynamic var navigationCount: UInt = 1
}

@MainActor private final class PageOnlyBaselineHost: NSObject {
    var entries: [PageOnlyBaselineTab] = []
    var navigations: [String] = []
    @objc(checkNavigate:disposition:) func navigate(_ url: String, disposition: String) {
        navigations.append(disposition)
    }
    @objc func tabs() -> [Any] { entries }
}

@Test @MainActor
func extensionPopupWaitsForStoredMetadataBeforeNavigating() throws {
    class_addProtocol(PageOnlyBaselineHost.self, objc_getProtocol("ARWindowHostAPI")!)
    class_addProtocol(PageOnlyBaselineTab.self, objc_getProtocol("ARTabAPI")!)
    let runtime = Runtime(), host = PageOnlyBaselineHost(), popup = PageOnlyBaselineHost()
    let tab = PageOnlyBaselineTab()
    tab.itemId = "t"
    host.entries = [tab]
    runtime.host = (host as! any ARWindowHostAPI)
    let target = popup as! any ARWindowHostAPI
    runtime.browserCheckSeedID = tab.itemId
    func stored(_ title: String) throws -> [[String]] {
        let record = ["kind": ["Tab": ["url": tab.url, "saved_title": title]]]
        let data = try JSONSerialization.data(withJSONObject: record, options: .sortedKeys)
        return [["item", "t", String(decoding: data, as: UTF8.self)]]
    }
    let pending = ##"{"hash":"#popup","popupResult":null,"probeError":null}"##
    for title in [
        "Probe", ##"{"hash":"#popup"}"##, pending,
        ##"{"hash":"","popupResult":{"type":"popup"}}"##,
        ##"{"hash":"#popup","popupResult":{"type":"normal"}}"##,
        ##"{"hash":"#popup","popupResult":{"type":"popup"},"probeError":"failed"}"##
    ] {
        tab.title = title
        let matching = try stored(title)
        #expect(!runtime.navigateExtensionPopup(target, rows: matching))
    }
    tab.title = ##"{"hash":"#popup","popupResult":{"type":"popup"},"probeError":null,"focusEvents":[1]}"##
    let stale = try stored(pending)
    let rows = try stored(tab.title)
    runtime.browserCheckSeedID = "other"
    #expect(!runtime.navigateExtensionPopup(target, rows: rows))
    runtime.browserCheckSeedID = tab.itemId
    #expect(!runtime.navigateExtensionPopup(target, rows: nil))
    #expect(!runtime.navigateExtensionPopup(target, rows: stale))
    tab.navigationCount = 0
    #expect(!runtime.navigateExtensionPopup(target, rows: rows))
    #expect(runtime.quitBefore == nil)
    #expect(popup.navigations.isEmpty)
    tab.navigationCount = 1
    #expect(runtime.navigateExtensionPopup(target, rows: rows))
    #expect(runtime.quitBefore == rows)
    #expect(popup.navigations == ["current"])
    tab.title = tab.title.replacingOccurrences(of: "[1]", with: "[1,2]")
    let changed = try stored(tab.title)
    #expect(extensionPopupRowsMatchBeforeSave(runtime.quitBefore, rows, probe: tab.itemId))
    #expect(!runtime.setPageOnlyBaseline(rows))
    #expect(runtime.quitBefore == rows)
    #expect(extensionPopupRowsMatchBeforeSave(runtime.quitBefore, changed, probe: tab.itemId))
    #expect(runtime.setPageOnlyBaseline(changed))
    #expect(pageOnlyRowsUnchanged(runtime.quitBefore, changed))
    #expect(!pageOnlyRowsUnchanged(runtime.quitBefore, rows))
    #expect(!pageOnlyRowsUnchanged(runtime.quitBefore, nil))
    #expect(pageOnlyTraceDiff(rows, nil).first?["kind"] as? String == "missing")
}

@Test func extensionPopupAllowsOnlyTheProbeTitleToChangeBeforeSave() {
    let old = #"{"kind":{"Tab":{"saved_title":"Old","url":"a","pinned":true},"extra":1}}"#
    let new = old.replacingOccurrences(of: "Old", with: "New")
    let before = [["item", "probe", old], ["item", "other", old]]
    let after = [["item", "probe", new], before[1]]
    #expect(extensionPopupRowsMatchBeforeSave(before, after, probe: "probe"))
    #expect(!extensionPopupRowsMatchBeforeSave(before, after, probe: "other"))
    #expect(!extensionPopupRowsMatchBeforeSave(before, [after[0], ["item", "other", new]], probe: "probe"))
    #expect(!extensionPopupRowsMatchBeforeSave(before, [after[0]], probe: "probe"))
    for body in [
        new.replacingOccurrences(of: "true", with: "false"),
        new.replacingOccurrences(of: "extra", with: "another"),
        new.replacingOccurrences(of: "\"a\"", with: "\"b\""),
        new.replacingOccurrences(of: "saved_title", with: "title"),
        "invalid"
    ] {
        #expect(!extensionPopupRowsMatchBeforeSave(before, [["item", "probe", body], before[1]], probe: "probe"))
    }
    #expect(!pageOnlyRowsUnchanged(after, before))
}

@Test @MainActor
func pageOnlyBaselineWaitsForEveryRegularTabsStoredMetadata() {
    class_addProtocol(PageOnlyBaselineHost.self, objc_getProtocol("ARWindowHostAPI")!)
    class_addProtocol(PageOnlyBaselineTab.self, objc_getProtocol("ARTabAPI")!)
    let runtime = Runtime(), child = Runtime()
    runtime.children = [child]
    let host = PageOnlyBaselineHost(), childHost = PageOnlyBaselineHost()
    runtime.host = host as! any ARWindowHostAPI
    child.host = childHost as! any ARWindowHostAPI
    let rootTab = PageOnlyBaselineTab(), childTab = PageOnlyBaselineTab()
    rootTab.itemId = "root"; childTab.itemId = "child"
    host.entries = [rootTab]; childHost.entries = [childTab]
    let matching = #"{"kind":{"Tab":{"url":"https://example.test/new","saved_title":"New"}}}"#
    let lagging = #"{"kind":{"Tab":{"url":"https://example.test/old","saved_title":"Old"}}}"#
    let before = [["item", "root", matching], ["item", "child", lagging]]
    #expect(!runtime.setPageOnlyBaseline(before))
    #expect(runtime.quitBefore == nil)
    let after = [["item", "root", matching], ["item", "child", matching]]
    childHost.entries = []
    #expect(!runtime.setPageOnlyBaseline(after))
    childHost.entries = [childTab]
    childTab.isLoading = true
    #expect(!runtime.setPageOnlyBaseline(after))
    #expect(runtime.quitBefore == nil)
    childTab.isLoading = false
    #expect(runtime.setPageOnlyBaseline(after))
    #expect(runtime.quitBefore == after)
    #expect(!pageOnlyRowsUnchanged(before, after))
}

@Test func pageOnlyDiffNamesMetadataChangesWithoutExposingTheirValues() {
    let before = [["item", "t", #"{"kind":{"Tab":{"url":"https://example.test/old","saved_title":"Old private title"}}}"#]]
    let after = [["item", "t", #"{"kind":{"Tab":{"url":"https://example.test/new","saved_title":"New private title"}}}"#]]
    let diff = pageOnlyTraceDiff(before, after)
    #expect(diff.count == 1)
    #expect(diff.first?["fields"] as? [String] == ["kind"])
    #expect(diff.first?["tab_fields"] as? [String] == ["url", "saved_title"])
    #expect(Set(diff.first?.keys.map { $0 } ?? []) == Set(["kind", "id", "fields", "tab_fields"]))
    #expect(pageOnlyTraceDiff(before, before).isEmpty)
    #expect(!pageOnlyRowsUnchanged(before, after))
    #expect(pageOnlyRowsUnchanged(before, before))
}

@Test func pageOnlyTraceOmitsTabMetadataAndDeviceRows() {
    let rows = [
        ["space", "s", #"{"title":"Work"}"#],
        ["item", "t", #"{"title":"Private title","kind":{"Tab":{"url":"https://example.test/secret","saved_title":"Secret"}}}"#],
        ["window", "w", "{}"], ["last_selected", "l", "{}"],
    ]
    #expect(pageOnlyTraceRows(rows) == [["kind": "space", "id": "s", "title": "Work"], ["kind": "item", "id": "t"]])
    #expect(pageOnlyTraceRows(nil) == nil)
}
