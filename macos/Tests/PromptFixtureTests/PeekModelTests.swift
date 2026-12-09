import Testing
@testable import Ararat

struct PeekModelTests {
    private final class Preview {}

    @Test func shiftClickWorksWithoutPinAndUsesTheWindowHistoryPolicy() {
        #expect(PeekRoute.link(activation: .shiftClick, pinnedOrFavorite: false, crossSite: false,
                               shiftEnabled: true, automaticEnabled: false, privateWindow: false)
                == .preview(recordHistory: true))
        #expect(PeekRoute.link(activation: .shiftClick, pinnedOrFavorite: false, crossSite: false,
                               shiftEnabled: true, automaticEnabled: false, privateWindow: true)
                == .preview(recordHistory: false))
        #expect(PeekRoute.link(activation: .shiftClick, pinnedOrFavorite: true, crossSite: true,
                               shiftEnabled: false, automaticEnabled: true, privateWindow: false) == .chromium)
    }

    @Test func automaticPeekRequiresACrossSiteLinkFromAPinOrFavorite() {
        func route(pinnedOrFavorite: Bool, crossSite: Bool, enabled: Bool = true) -> PeekRoute {
            .link(activation: .primaryClick, pinnedOrFavorite: pinnedOrFavorite, crossSite: crossSite,
                  shiftEnabled: false, automaticEnabled: enabled, privateWindow: false)
        }
        #expect(route(pinnedOrFavorite: true, crossSite: true) == .preview(recordHistory: true))
        #expect(route(pinnedOrFavorite: false, crossSite: true) == .chromium)
        #expect(route(pinnedOrFavorite: true, crossSite: false) == .chromium)
        #expect(route(pinnedOrFavorite: true, crossSite: true, enabled: false) == .chromium)
    }

    @Test func switchingSourcesKeepsTheirOwnPreviewInstances() {
        var model = PeekModel<Preview>()
        let first = Preview(), second = Preview()
        let retainedFirst = model.retain(first, for: "a")
        let retainedDuplicate = model.retain(Preview(), for: "a")
        let retainedSecond = model.retain(second, for: "b")
        #expect(retainedFirst)
        #expect(!retainedDuplicate)
        #expect(retainedSecond)
        #expect(model.preview(for: "a") === first)
        #expect(model.preview(for: "b") === second)
        #expect(model.preview(for: nil) == nil)
        #expect(model.preview(for: "a") === first)
        model.discard { $0 === second }
        #expect(model.preview(for: "b") == nil)
        #expect(model.preview(for: "a") === first)
    }

    @Test func promotionConsumesOnlyTheCurrentPreviewAfterInsertion() {
        var model = PeekModel<Preview>()
        let first = Preview(), second = Preview()
        _ = model.retain(first, for: "a")
        _ = model.retain(second, for: "b")
        #expect(model.beginPromotion(from: "a") === first)
        #expect(model.beginPromotion(from: "a") == nil)
        let dismissedDuringPromotion = model.dismiss(from: "a", preview: first)
        #expect(!dismissedDuringPromotion)
        #expect(!model.canPromote(first, from: "a", activeSource: "b"))
        model.finishPromotion(first, from: "a", inserted: false)
        #expect(model.preview(for: "a") === first)
        #expect(model.beginPromotion(from: "a") === first)
        #expect(model.canPromote(first, from: "a", activeSource: "a"))
        model.finishPromotion(first, from: "a", inserted: true)
        #expect(model.preview(for: "a") == nil)
        #expect(model.preview(for: "b") === second)
    }

    @Test func closingTheSourceInvalidatesAPendingPromotion() {
        var model = PeekModel<Preview>()
        let preview = Preview()
        _ = model.retain(preview, for: "live")
        #expect(model.beginPromotion(from: "live") === preview)
        model.discard { $0 === preview }
        #expect(!model.canPromote(preview, from: "live", activeSource: "live"))
        model.finishPromotion(preview, from: "live", inserted: false)
        #expect(model.preview(for: "live") == nil)
    }

    @Test func pendingPromotionDoesNotKeepAPreviewAfterItsSourceCloses() {
        var model = PeekModel<Preview>()
        var preview: Preview? = Preview()
        weak let retained = preview
        if let preview { _ = model.retain(preview, for: "live") }
        _ = model.beginPromotion(from: "live")
        preview = nil
        #expect(retained != nil)
        model.discard { _ in true }
        #expect(retained == nil)
    }

    @Test(arguments: [
        "https://meet.google.com/abc-defg-hij",
        "https://zoom.us/j/123",
        "https://us02web.zoom.us/my/lecture",
        "https://zoom.us/wc/123/join",
        "https://teams.microsoft.com/l/meetup-join/example",
        "https://teams.live.com/meet/example",
        "https://teams.live.com/meet",
        "https://example.webex.com/meet/example",
    ])
    func recognizedMeetingLinks(address: String) {
        #expect(PeekMeeting.matches(address))
    }

    @Test(arguments: [
        "https://zoom.us.example.com/j/123",
        "https://meet.google.com.evil.test/abc-defg-hij",
        "https://meet.google.com@evil.test/abc-defg-hij",
        "https://zoom.us/signin",
        "https://teams.microsoft.com/meetings",
        "https://teams.live.com/chat/1",
        "https://webex.com/meet/example",
    ])
    func meetingLookAlikesUseTheNormalPeekRules(address: String) {
        #expect(!PeekMeeting.matches(address))
    }
}
