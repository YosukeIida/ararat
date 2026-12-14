import AppKit
import AraratEngineAPI
import ObjectiveC.runtime
import Testing
@testable import AraratKit
@testable import AraratUI

@MainActor private final class CardTab: NSObject {
    @objc let liveId = "live"
    @objc let itemId = "live"
    @objc let title = "Tab title"
    @objc let url = "https://example.test"
    @objc var favicon: NSImage? { nil }
}

struct MediaCardSelectionTests {
    private func source(_ live: String, _ order: UInt64, playing: Bool = true, visible: Bool = false,
                        generation: UInt64 = 1, title: String = "Track") -> TabMediaSession {
        TabMediaSession(["live": live, "item": live, "generation": generation, "order": order,
                         "controllable": true, "playing": playing, "visible": visible, "audible": playing, "muted": false,
                         "previous": false, "next": true, "title": title, "artwork": [String](),
                         "canEnterPiP": false, "inPiP": false])!
    }

    @Test func choosesHiddenPlayingThenMostRecentThenLiveID() {
        let model = MediaCardSelection()
        let candidates = [source("visible", 12, visible: true), source("paused", 13, playing: false),
                          source("b", 3), source("a", 3), source("old", 2)]
        #expect(model.candidate(in: candidates)?.live == "a")
        #expect(model.candidate(in: candidates.reversed())?.live == "a")
        #expect(model.candidate(in: Array(candidates.prefix(2)))?.live == "paused")
        #expect(model.candidate(in: [candidates[0]]) == nil)
    }

    @Test func dismissalSurvivesPauseAndTitleChangeUntilPlaybackOrderOrGenerationChanges() {
        var model = MediaCardSelection()
        model.dismiss(source("a", 3))
        #expect(model.candidate(in: [source("a", 3, playing: false, title: "Changed")]) == nil)
        #expect(model.candidate(in: [source("a", 4)])?.live == "a")
        #expect(model.candidate(in: [source("a", 3, generation: 2)])?.live == "a")
    }
}

extension MediaCardSelectionTests {
    @Test @MainActor func backgroundTabWithoutEligibleSessionHasNoCard() throws {
        let card = SidebarMediaCard()
        class_addProtocol(CardTab.self, objc_getProtocol("ARTabAPI")!)
        let tab = try #require(CardTab() as? any ARTabAPI)
        card.update([source("live", 1)], tabs: [tab])
        #expect(!card.isHidden)
        card.update([], tabs: [tab])
        #expect(card.isHidden && card.source == nil)
    }

    @Test @MainActor func spaceActivatesMediaPlaybackOnce() throws {
        let card = SidebarMediaCard()
        class_addProtocol(CardTab.self, objc_getProtocol("ARTabAPI")!)
        let tab = try #require(CardTab() as? any ARTabAPI)
        card.update([source("live", 1)], tabs: [tab])
        let buttons = card.subviews.compactMap { $0 as? NSStackView }.flatMap(\.arrangedSubviews).compactMap { $0 as? NSButton }
        let pause = try #require(buttons.first { $0.accessibilityLabel() == "Pause" })
        var actions: [ARTabMediaAction] = []
        card.onAction = { action, _ in actions.append(action) }
        func space(_ modifiers: NSEvent.ModifierFlags = [], repeat isRepeat: Bool = false) throws {
            let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers,
                timestamp: 0, windowNumber: 0, context: nil, characters: " ", charactersIgnoringModifiers: " ",
                isARepeat: isRepeat, keyCode: 49))
            pause.keyDown(with: event)
        }
        try space()
        try space(repeat: true)
        try space(.control)
        try space(.shift)
        pause.isEnabled = false
        try space()
        #expect(actions == [.pause])
    }

    @Test @MainActor func retainedPausedSourceOffersUnmuteAndDisablesUnavailablePlayback() throws {
        let card = SidebarMediaCard()
        class_addProtocol(CardTab.self, objc_getProtocol("ARTabAPI")!)
        let tab = try #require(CardTab() as? any ARTabAPI)
        let held = try #require(TabMediaSession(["live": "live", "item": "live", "generation": UInt64(7),
            "order": UInt64(4), "controllable": false, "playing": false, "audible": false, "muted": true,
            "previous": false, "next": false, "visible": false, "title": "Track", "artwork": [String](),
            "canEnterPiP": false, "inPiP": false]))
        card.update([held], tabs: [tab])
        #expect(card.source == held && !card.isHidden)
        let buttons = card.subviews.compactMap { $0 as? NSStackView }.flatMap(\.arrangedSubviews).compactMap { $0 as? NSButton }
        let play = try #require(buttons.first { $0.accessibilityLabel() == "Play" })
        let speaker = try #require(buttons.first { $0.accessibilityLabel() == "Unmute tab" })
        #expect(!play.isEnabled && speaker.isEnabled)
        var actions: [ARTabMediaAction] = []
        card.onAction = { action, _ in actions.append(action) }
        speaker.performClick(nil)
        speaker.performClick(nil)
        card.update([source("live", 4)], tabs: [tab])
        speaker.performClick(nil)
        #expect(actions == [.unmute, .unmute, .mute])
    }

    @Test @MainActor func footerStaysFixedAtMinimumWidth() {
        let sidebar = SidebarView(snapshot: .init(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
        sidebar.frame = .init(x: 0, y: 0, width: SidebarMetrics.minimumWidth, height: 720)
        sidebar.layoutSubtreeIfNeeded()
        let dock = sidebar.dockCheckView
        let baseline = sidebar.convert(dock.bounds, from: dock)
        let card = sidebar.mediaCard
        card.isHidden = false
        sidebar.layoutSubtreeIfNeeded()
        #expect(sidebar.convert(dock.bounds, from: dock) == baseline)
        #expect(card.enclosingScrollView == nil)
        #expect(card.bounds.height == 56)
        let rows = card.subviews.compactMap { $0 as? NSStackView }
        #expect(rows.count == 2)
        for row in rows {
            let frames = row.arrangedSubviews.map { card.convert($0.bounds, from: $0) }
            #expect(frames.allSatisfy { !$0.isEmpty && card.bounds.contains($0) }, "Controls \(frames) inside card \(card.bounds)")
            #expect(zip(frames, frames.dropFirst()).allSatisfy { $0.maxX <= $1.minX })
        }
        card.isHidden = true
        sidebar.layoutSubtreeIfNeeded()
        #expect(sidebar.convert(dock.bounds, from: dock) == baseline)
    }
}
