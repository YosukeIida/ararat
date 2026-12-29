import AppKit
import AraratKit
import Testing
@testable import AraratUI

@Test @MainActor
func siteControlsCloseTracePreservesConsentAndReportsOnlySuppliedReasons() {
    _ = NSApplication.shared
    let controls = SiteControlsPopover()
    let popover = NSPopover()
    #expect(controls.popoverShouldClose(popover))
    var lines: [String] = []
    controls.checkTrace = { lines.append($0) }
    #expect(controls.popoverShouldClose(popover))
    controls.popoverWillClose(Notification(name: NSPopover.willCloseNotification, object: popover))
    let reason = NSPopover.CloseReason.standard.rawValue
    controls.popoverWillClose(Notification(name: NSPopover.willCloseNotification, object: popover,
                                           userInfo: [NSPopover.closeReasonUserInfoKey: reason]))
    #expect(lines.map { $0.split(separator: " ").first } == ["popover=popoverShouldClose", "popover=popoverWillClose", "popover=popoverWillClose"])
    #expect(lines.prefix(2).allSatisfy { $0.contains(" reason=nil ") })
    #expect(lines.last?.contains(" reason=\(reason) ") == true)
    #expect(lines.allSatisfy { $0.contains(" hostWindow=nil popoverWindow=nil ") })
    #expect(lines.allSatisfy { $0.contains(" t=") && $0.contains(" keyWindow=") && $0.contains(" front=") && $0.contains(" event=") })
}

@Test @MainActor
func siteControlsTraceRecordsEventMetadataWithoutInput() throws {
    _ = NSApplication.shared
    let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                                             timestamp: 12.5, windowNumber: 42, context: nil,
                                             characters: "x", charactersIgnoringModifiers: "x",
                                             isARepeat: false, keyCode: 7))
    #expect(SiteControlsPopover.eventTrace(event) == "event=10 eventWindow=42 eventTime=12.5")
    #expect(SiteControlsPopover.eventTrace(nil) == "event=nil")
}

private func siteState(security: String, chain: [Data] = []) -> SiteState {
    SiteState(["document": "https://docs.example.org/page", "origin": "https://docs.example.org",
               "security": security, "certificateChain": chain, "permissions": [], "blocked": false,
               "internal": false])!
}

@Test @MainActor
func spotifyPlaybackExplainsSafariAndKeepsEveryReasonInsideSiteControls() throws {
    _ = NSApplication.shared
    var model = siteState(security: "secure")
    let content = SiteControlsContent(model: model, includesFullPage: true)
    #expect(content.playbackLabel == nil)
    for status in SpotifyPlayback.allCases {
        model.spotifyPlayback = status
        content.rebuild(model: model)
        content.frame.size = content.preferredSize
        content.layoutSubtreeIfNeeded()
        let label = try #require(content.playbackLabel)
        let rect = content.convert(label.bounds, from: label)
        #expect(content.bounds.insetBy(dx: 8, dy: 0).contains(NSPoint(x: rect.minX, y: rect.midY)))
        #expect(content.bounds.insetBy(dx: 8, dy: 0).contains(NSPoint(x: rect.maxX - 1, y: rect.midY)))
        #expect(rect.maxY < content.footerFrame.minY)
        #expect(label.maximumNumberOfLines == 0)
        #expect(label.fittingSize.height <= rect.height + 1)
        if status == .player {
            #expect(label.stringValue.contains("Safari"))
            #expect(label.stringValue.contains("To stop this, turn off"))
            #expect(label.stringValue.contains("Settings › Websites"))
            #expect(label.stringValue.contains("restart"))
        } else {
            #expect(label.stringValue == status.notice)
        }
    }
    content.rebuild(model: siteState(security: "secure"))
    #expect(content.playbackLabel == nil)
}

@Test @MainActor
func spotifyNoticesFitNarrowAndWidePagesAndKeepAnActionForEveryReason() throws {
    _ = NSApplication.shared
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let container = SidebarContainerView(sidebar: sidebar, page: NSView())
    let messages = SpotifyPlayback.allCases.compactMap { $0.notice }
    #expect(Set(messages).count == 9)
    #expect(SpotifyPlayback(rawValue: "retry")?.notice?.contains("Reload the page") == true)
    #expect(SpotifyPlayback.unavailable.notice?.contains("Open Spotify in Safari") == true)
    #expect(SpotifyPlayback.proxy.notice == "Spotify can’t play in Ararat through a proxy. Open Spotify in Safari.")
    for width: CGFloat in [580, 760, 1200] {
        container.frame.size = NSSize(width: width, height: 640)
        container.layoutSubtreeIfNeeded()
        for message in messages {
            container.showPlaybackNotice(message)
            let state = container.checkToastState
            #expect(state.message == message && state.page.contains(state.frame))
            #expect(container.checkPlaybackNoticeFits)
            #expect(["Open ", "Reload ", "Try "].contains { message.contains($0) })
            #expect(!["WebKit", "FairPlay", "CDM", "license", "key"].contains { message.contains($0) })
        }
        container.showLinkCopied()
        #expect(container.checkToastState.frame.height == ToastPresentation.height)
    }
}

@Test @MainActor
func siteControlsActionRowIsOneRowOfIconButtonsWithTooltips() {
    _ = NSApplication.shared
    let content = SiteControlsContent(model: siteState(security: "secure", chain: [Data([0x01])]),
                                      includesFullPage: true)
    content.frame = NSRect(x: 0, y: 0, width: SiteControlsContent.width, height: 300)
    content.layoutSubtreeIfNeeded()
    #expect(content.actionTitles == ["Screenshot a region", "Capture the full page"])
    let row = content.checkActionRow
    #expect(row.sameRow)
    #expect(row.height == 48)
    #expect(row.equalWidth)
    #expect(row.iconOnly)
    #expect(row.tooltipsMatch)
    #expect(content.actionFrames.count == 2)
    #expect(content.actionFrames[0].width == content.actionFrames[1].width)
    // The footer holds the pill and All Site Settings… at the two ends of one band.
    #expect(content.footerTitle == "Secure")
    #expect(content.pillStyle == .secure)
    #expect(content.footerEnabled)
    #expect(content.allSiteSettingsTitle == "All Site Settings…")
    #expect(abs(content.allSiteSettingsFrame.minY - content.footerFrame.minY) < 0.5)
    #expect(content.allSiteSettingsFrame.minX > content.footerFrame.maxX)
    #expect(content.footerFrame.height == SiteControlsContent.pillHeight)
}

/// A page without connection information keeps the quiet pill with its own words; an insecure
/// page takes the warning style. The board draws neither state's pill text, so this pins ours.
@Test @MainActor
func siteControlsPillFollowsThePagesVerdict() {
    _ = NSApplication.shared
    let neutral = SiteControlsContent(model: siteState(security: "none"), includesFullPage: true)
    neutral.frame = NSRect(x: 0, y: 0, width: SiteControlsContent.width, height: 300)
    neutral.layoutSubtreeIfNeeded()
    #expect(neutral.allSiteSettingsFrame.minX - neutral.footerFrame.maxX == 8)
    #expect(neutral.footerFrame.width > 0)
    #expect(neutral.footerTitle == "No connection information")
    #expect(neutral.pillStyle == .neutral)
    #expect(!neutral.footerEnabled)
    let warn = SiteControlsContent(model: siteState(security: "not_secure"), includesFullPage: true)
    #expect(warn.footerTitle == "Not Secure")
    #expect(warn.pillStyle == .warn)
    #expect(!warn.footerEnabled)
    let bad = SiteControlsContent(model: siteState(security: "error"), includesFullPage: true)
    #expect(bad.footerTitle == "Not Secure")
    #expect(bad.pillStyle == .bad)
    let secure = SiteControlsContent(model: siteState(security: "secure", chain: [Data([0x01])]), includesFullPage: true)
    #expect(secure.footerTitle == "Secure")
    #expect(secure.pillStyle == .secure)
    #expect(secure.footerEnabled)
    #expect(secure.checkClickFooter())
}

/// The full-page row stays one of the two icons when it is left out.
@Test @MainActor
func siteControlsActionRowHoldsOneTileWhenTheFullPageRowIsOff() {
    _ = NSApplication.shared
    let content = SiteControlsContent(model: siteState(security: "secure"), includesFullPage: false)
    content.frame = NSRect(x: 0, y: 0, width: SiteControlsContent.width, height: 300)
    content.layoutSubtreeIfNeeded()
    #expect(content.actionTitles == ["Screenshot a region"])
    #expect(content.checkActionRow.sameRow && content.checkActionRow.iconOnly)
}

@Test @MainActor
func siteControlsExplainsWhyExtensionsCannotRunOnInternalPages() throws {
    _ = NSApplication.shared
    let state = try #require(SiteState(["document": "chrome://settings/", "origin": "chrome://settings", "internal": true]))
    let content = SiteControlsContent(model: siteState(security: "secure"), includesFullPage: true)
    content.updateExtensions([try #require(ExtensionActionItem(["id": "fern", "enabled": true]))])
    content.rebuild(model: state)
    @MainActor func descendants(_ view: NSView) -> [NSView] {
        view.subviews + view.subviews.flatMap { descendants($0) }
    }
    let views = descendants(content)
    let labels = views.compactMap { ($0 as? NSTextField)?.stringValue }
    #expect(labels.contains("Extensions cannot run on Ararat pages."))
    #expect(!views.contains { $0 is ExtensionActionButton })
    content.rebuild(model: siteState(security: "secure"))
    #expect(descendants(content).contains { $0 is ExtensionActionButton })
}

@Test @MainActor
func siteControlsListsAllActionsAfterPermissionsAndUpdatesInPlace() throws {
    _ = NSApplication.shared
    let state = try #require(SiteState(["document": "https://example.org/", "origin": "https://example.org",
                                       "permissions": [["type": "geolocation"]]]))
    let content = SiteControlsContent(model: state, includesFullPage: true)
    var items = (0..<6).map { ExtensionActionItem(["id": String($0), "enabled": $0 != 4, "pinned": $0 == 0])! }
    content.updateExtensions(items)
    content.setFrameSize(content.preferredSize)
    content.layoutSubtreeIfNeeded()
    let grid = content.extensionGrid
    let sections = content.sectionFrames
    try #require(sections.count == 3)
    #expect(sections[2].minY - sections[1].maxY == 16)
    #expect(sections[2].contains(content.convert(grid.bounds, from: grid)))
    let first = try #require(grid.checkButton("0"))
    #expect(first.frame == NSRect(x: 0, y: 0, width: 40, height: 40))
    #expect(first.layer?.cornerRadius == 8)
    #expect(grid.checkButton("4")?.frame.maxX == 230)
    #expect(grid.checkButton("4")?.isEnabled == false)
    let last = try #require(grid.checkButton("5"))
    #expect(last.frame == NSRect(x: 0, y: 48, width: 40, height: 40))
    var opened = ""
    grid.onOpen = { item, _ in opened = item.id }
    last.performClick(nil)
    #expect(opened == "5")
    items[5].badgeText = "3"
    items[5].pinned = true
    content.updateExtensions([items[5]])
    #expect(grid.checkButton("0") == nil)
    #expect(grid.checkButton("5")?.accessibilityValue() as? String == "Badge 3")
    #expect(grid.checkButton("5")?.item.pinned == true)
    content.updateExtensions([])
    #expect(content.sectionFrames.count == 2)
}

@Test @MainActor
func siteControlsScrollsToTheLastAction() throws {
    _ = NSApplication.shared
    let content = SiteControlsContent(model: siteState(security: "secure"), includesFullPage: true)
    content.updateExtensions((0..<31).map { ExtensionActionItem(["id": String($0), "enabled": true])! })
    content.setFrameSize(content.preferredSize)
    content.layoutSubtreeIfNeeded()
    let grid = content.extensionGrid
    let last = try #require(grid.checkButton("30"))
    #expect(grid.visibleRect.height == 184)
    #expect(!grid.visibleRect.intersects(last.frame))
    grid.scrollToVisible(last.frame)
    #expect(grid.visibleRect.contains(last.frame))
}
