import AppKit
import AraratKit
import Testing
@testable import AraratUI

@Test @MainActor
func wheelWorkRequiresExplicitScrollTracing() throws {
    let before = CACurrentMediaTime()
    let work = SpaceWheelWork()
    if CommandLine.arguments.contains("--ararat-trace-space-scroll") {
        let interval = try #require(work)
        #expect((before...CACurrentMediaTime()).contains(interval.start))
        interval.end("test")
    } else {
        #expect(work == nil)
    }
}

@Test @MainActor
func timerObserverMarksRequireScrollTracingAndMotionSampling() {
    let trace = SpaceWheelMotionTrace()
    trace.begin("observer-test")
    defer { trace.finish("check-complete") }
    CFRunLoopRunInMode(.defaultMode, 0.001, false)
    let points = ["before-timers", "before-timers-end", "before-sources"]
    let names = trace.marks.compactMap { $0["name"] as? String }.filter(points.contains)
    if SpaceScrollTrace.enabled && SpaceWheelMotionTrace.diagnosesLayers {
        #expect(Array(names.prefix(3)) == points)
    } else {
        #expect(names.isEmpty)
    }
}

@Test
func scrollClassificationUsesEitherPhase() {
    #expect(SpaceScrollEvent(dx: 1, time: 0).kind == .wheel)
    for phase in [SpaceScrollEvent.Phase.mayBegin, .began, .changed, .ended, .cancelled] {
        #expect(SpaceScrollEvent(dx: 1, phase: phase, time: 0).kind == .trackpad)
    }
    #expect(SpaceScrollEvent(dx: 1, momentum: true, time: 0).kind == .trackpad)
}

@Test @MainActor
func wheelAccumulatesOnlyWithinFortyNineMilliseconds() {
    for delay in [0.040, 0.049, 0.050] {
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        let first = state.handle(.init(dx: -0.6, time: 0), index: 0, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        let second = state.handle(.init(dx: -0.6, time: delay), index: 0, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        #expect(first == .ignored)
        #expect(second == (delay <= 0.049 ? .settle(index: 1, offset: 0, switched: true) : .ignored))
    }
}

@Test @MainActor
func wheelThresholdIsStrictAndItsWindowSlides() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    let one = state.handle(.init(dx: -1, time: 0), index: 0, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let above = state.handle(.init(dx: -0.01, time: 0.01), index: 0, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    #expect(one == .ignored)
    #expect(above == .settle(index: 1, offset: 0, switched: true))
    statePause = -Double.infinity
    state = SpaceScrollState()
    for time in [0.0, 0.030, 0.060] {
        let action = state.handle(.init(dx: -0.4, time: time), index: 0, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        #expect(action == .ignored)
    }
    let accumulated = state.handle(.init(dx: -0.4, time: 0.070), index: 0, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    #expect(accumulated == .settle(index: 1, offset: 0, switched: true))
}

@Test @MainActor
func wheelInversionAndDirectionMatchArc() {
    for inverted in [false, true] {
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        let action = state.handle(.init(dx: -2, inverted: inverted, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        #expect(action == .settle(index: inverted ? 0 : 2, offset: 0, switched: true))
    }
}

@Test @MainActor
func wheelPauseIsMeasuredFromTheSwitchAndDoesNotExtend() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    let first = state.handle(.init(dx: -2, time: 0), index: 0, count: 4, pitch: 180, wheelPausedUntil: &statePause)
    #expect(first == .settle(index: 1, offset: 0, switched: true))
    for time in [0.030, 0.100, 0.249] {
        let action = state.handle(.init(dx: -20, time: time), index: 1, count: 4, pitch: 180, wheelPausedUntil: &statePause)
        #expect(action == .ignored)
    }
    let afterPause = state.handle(.init(dx: -2, time: 0.250), index: 1, count: 4, pitch: 180, wheelPausedUntil: &statePause)
    #expect(afterPause == .settle(index: 2, offset: 0, switched: true))
}

@Test @MainActor
func wheelVerticalInputPassesThroughEvenDuringPause() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    _ = state.handle(.init(dx: -2, time: 0), index: 0, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let vertical = state.handle(.init(dx: -2, dy: -3, time: 0.010), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let tie = state.handle(.init(dx: 2, dy: 2, time: 0.020), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    #expect(vertical == .vertical)
    #expect(tie == .vertical)
}

@Test @MainActor
func trackpadFollowsHalfItsDeltaWithoutInverting() {
    for inverted in [false, true] {
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        let first = state.handle(.init(dx: -4, phase: .began, inverted: inverted, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        let next = state.handle(.init(dx: -8, phase: .changed, inverted: inverted, time: 0.010), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        #expect(first == .follow(-2))
        #expect(next == .follow(-6))
    }
}

@Test @MainActor
func trackpadLocksToItsFirstNonzeroAxis() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    _ = state.handle(.init(dx: 0, phase: .began, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let horizontal = state.handle(.init(dx: -4, dy: 1, phase: .changed, time: 0.010), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let staysHorizontal = state.handle(.init(dx: -2, dy: 100, phase: .changed, time: 0.020), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    #expect(horizontal == .follow(-2))
    #expect(staysHorizontal == .follow(-3))
    statePause = -Double.infinity
    state = SpaceScrollState()
    let vertical = state.handle(.init(dx: 1, dy: 4, phase: .began, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let staysVertical = state.handle(.init(dx: 100, dy: 1, phase: .changed, time: 0.010), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    _ = state.handle(.init(dx: 0, phase: .ended, time: 0.020), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let momentum = state.handle(.init(dx: 0, dy: 20, momentum: true, time: 0.030), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    #expect(vertical == .vertical)
    #expect(staysVertical == .vertical)
    #expect(momentum == .vertical)
}

@Test @MainActor
func trackpadRecentVelocityPicksTheDirectionalBoundary() {
    for delta in [-2.0, 2] {
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        _ = state.handle(.init(dx: delta, phase: .began, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        let release = state.handle(.init(dx: 0, phase: .ended, time: 0.060), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        #expect(release == .settle(index: delta < 0 ? 2 : 0, offset: delta / 2, switched: true))
    }
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    _ = state.handle(.init(dx: -100, phase: .began, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    _ = state.handle(.init(dx: 1, phase: .changed, time: 0.200), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let reversed = state.handle(.init(dx: 0, phase: .ended, time: 0.250), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    #expect(reversed == .settle(index: 1, offset: -49.5, switched: false))
}

@Test @MainActor
func trackpadWithoutRecentVelocityUsesTheStrictHalfPageThreshold() {
    for delta in [-184.0, -180, -20, 20, 180, 184] {
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        _ = state.handle(.init(dx: delta, phase: .began, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        let release = state.handle(.init(dx: 0, phase: .ended, time: 0.120), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        let switches = abs(delta) > 180
        let target = switches ? (delta < 0 ? 2 : 0) : 1
        #expect(release == .settle(index: target, offset: delta / 2, switched: switches))
    }
}

@Test @MainActor
func horizontalGestureMomentumCannotSwitchAgain() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    _ = state.handle(.init(dx: -2, phase: .began, time: 0), index: 0, count: 4, pitch: 180, wheelPausedUntil: &statePause)
    _ = state.handle(.init(dx: 0, phase: .ended, time: 0.050), index: 0, count: 4, pitch: 180, wheelPausedUntil: &statePause)
    let momentum = state.handle(.init(dx: -200, momentum: true, time: 0.060), index: 1, count: 4, pitch: 180, wheelPausedUntil: &statePause)
    #expect(momentum == .ignored)
}

@Test @MainActor
func trackpadRubberBandsCreationAndKeepsLibraryOutwardMotionInert() {
    let expected = 255 * (1 - 1 / (0.15 * 200 / 255 + 1))
    for (index, delta) in [(-1, 400.0), (3, -400.0)] {
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        let sign = delta < 0 ? -1.0 : 1.0
        let offset = index == -1 ? 0 : sign * expected
        let follow = state.handle(.init(dx: delta, phase: .began, time: 0), index: index, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        let release = state.handle(.init(dx: 0, phase: .ended, time: 0.050), index: index, count: 3, pitch: 180, wheelPausedUntil: &statePause)
        #expect(follow == .follow(offset))
        #expect(release == .settle(index: index, offset: offset, switched: false))
    }
}

@Test @MainActor
func cancelledTrackpadGestureReturnsWithoutSwitching() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    _ = state.handle(.init(dx: -20, phase: .began, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let release = state.handle(.init(dx: 0, phase: .cancelled, time: 0.010), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    #expect(release == .settle(index: 1, offset: -10, switched: false))
}

@Test @MainActor
func wheelSwitchUsesTheExistingSpacePathAndPreservesItsPause() {
    let spaces = (0..<3).map { SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil, favorites: [], pinned: [], today: []) }
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: spaces))
    let cg = CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 2, wheel1: 0, wheel2: -2, wheel3: 0)!
    let event = NSEvent(cgEvent: cg)!
    sidebar.scrollWheel(with: event)
    #expect(sidebar.spaceShown == 1)
    sidebar.scrollWheel(with: event)
    #expect(sidebar.spaceShown == 1)
    sidebar.showSpace(at: 0)
    sidebar.scrollWheel(with: event)
    #expect(sidebar.spaceShown == 0)
}

@MainActor
private func scrollDescendants(_ view: NSView) -> [NSView] {
    view.subviews.flatMap { [$0] + scrollDescendants($0) }
}

@MainActor
private func trackpadEvent(dx: Int32, phase: CGScrollPhase?, momentum: Bool = false, time: Double) -> NSEvent {
    let cg = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: 0, wheel2: dx, wheel3: 0)!
    cg.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase?.rawValue ?? 0))
    cg.setIntegerValueField(.scrollWheelEventMomentumPhase, value: momentum ? 1 : 0)
    cg.timestamp = UInt64(time * 1_000_000_000)
    return NSEvent(cgEvent: cg)!
}

@Test @MainActor
func trackpadRoutesThroughTheRowScrollViewAndAnimatesNeighborPages() throws {
    let spaces = (0..<2).map { SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil, favorites: [], pinned: [], today: []) }
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: spaces))
    sidebar.frame = NSRect(x: 0, y: 0, width: 240, height: 720)
    sidebar.layoutSubtreeIfNeeded()
    let scroll = try #require(scrollDescendants(sidebar).compactMap { $0 as? NSScrollView }.first)
    let begin = trackpadEvent(dx: -20, phase: .began, time: 100)
    #expect(begin.phase == .began)
    scroll.scrollWheel(with: begin)
    let preview = try #require(scrollDescendants(sidebar).compactMap { $0 as? SidebarView }.first)
    #expect(preview.spaceShown == 1)
    #expect(preview.superview?.frame.minX == 240)
    #expect(preview.superview?.layer?.transform.m41 == -10)
    scroll.scrollWheel(with: trackpadEvent(dx: 0, phase: .ended, time: 100.050))
    #expect(sidebar.spaceShown == 1)
    let springs = scrollDescendants(sidebar).compactMap { $0.layer?.animation(forKey: "space.scroll") as? CASpringAnimation }
    let spring = try #require(springs.first)
    #expect(abs(spring.stiffness - pow(2 * .pi / 0.250, 2)) < 0.000001)
    let returningPreview = try #require(scrollDescendants(sidebar).compactMap { $0 as? SidebarView }.first)
    let returningPage = try #require(returningPreview.superview)
    let returningSpring = try #require(returningPage.layer?.animation(forKey: "space.scroll") as? CASpringAnimation)
    #expect(returningPage.frame.minX == -240)
    #expect(returningSpring.fromValue as? Double == 230)
    #expect(returningSpring.toValue as? Double == 0)
    #expect(returningPage.layer?.transform.m41 == 0)
    scroll.scrollWheel(with: trackpadEvent(dx: -200, phase: nil, momentum: true, time: 100.060))
    #expect(sidebar.spaceShown == 1)
}

@Test @MainActor
func longTrackpadDragsChooseTheNearestPageAndBandBeyondTheList() {
    for delta in [-541.0, 541] {
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        _ = state.handle(.init(dx: delta, phase: .began, time: 0), index: 3, count: 7, pitch: 180, wheelPausedUntil: &statePause)
        let release = state.handle(.init(dx: 0, phase: .ended, time: 0.200), index: 3, count: 7, pitch: 180, wheelPausedUntil: &statePause)
        #expect(release == .settle(index: delta < 0 ? 5 : 1, offset: delta / 2, switched: true))
    }
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    let follow = state.handle(.init(dx: -1160, phase: .began, time: 0), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    let offset = -180 + SpaceScrollState.rubberBand(-400)
    let release = state.handle(.init(dx: 0, phase: .ended, time: 0.050), index: 1, count: 3, pitch: 180, wheelPausedUntil: &statePause)
    #expect(follow == .follow(offset))
    #expect(release == .settle(index: 3, offset: offset, switched: true))
}

@Test @MainActor
func halfPageThresholdAndDirectionalReleaseScaleWithPitch() {
    for width in [164.0, 240, 500] {
        let pitch = width
        for sign in [-1.0, 1] {
            for factor in [0.99, 1.0, 1.01] {
                var statePause = -Double.infinity
                var state = SpaceScrollState()
                let delta = sign * pitch * factor
                _ = state.handle(.init(dx: delta, phase: .began, time: 0), index: 1, count: 3, pitch: pitch, wheelPausedUntil: &statePause)
                let release = state.handle(.init(dx: 0, phase: .ended, time: 0.200), index: 1, count: 3, pitch: pitch, wheelPausedUntil: &statePause)
                let target = factor > 1 ? (sign < 0 ? 2 : 0) : 1
                #expect(release == .settle(index: target, offset: delta / 2, switched: factor > 1))
            }
        }
        for (first, last, target) in [(-0.56, 0.01, 1), (-0.54, -0.01, 2)] {
            var statePause = -Double.infinity
            var state = SpaceScrollState()
            _ = state.handle(.init(dx: first * pitch, phase: .began, time: 0), index: 1, count: 3, pitch: pitch, wheelPausedUntil: &statePause)
            _ = state.handle(.init(dx: last * pitch, phase: .changed, time: 0.200), index: 1, count: 3, pitch: pitch, wheelPausedUntil: &statePause)
            let release = state.handle(.init(dx: 0, phase: .ended, time: 0.250), index: 1, count: 3, pitch: pitch, wheelPausedUntil: &statePause)
            guard case let .settle(index, offset, switched) = release else { Issue.record("Expected a release decision"); return }
            #expect(index == target)
            #expect(abs(offset + pitch * 0.275) < 0.000001)
            #expect(switched == (target != 1))
        }
    }
}

@Test @MainActor
func neighborPagesUseTheSidebarWidthWithPaddingInBothForms() throws {
    for floating in [false, true] {
        for width: CGFloat in [164, 240, 500] {
            let spaces = (0..<3).map { SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil, favorites: [], pinned: [], today: []) }
            let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: spaces))
            sidebar.showSpace(at: 1)
            let container = SidebarContainerView(sidebar: sidebar, page: NSView())
            container.frame = NSRect(x: 0, y: 0, width: 1100, height: 720)
            container.layoutSubtreeIfNeeded()
            if floating { container.toggleSidebar() }
            container.resizeHandle.sidebarWidth = width
            sidebar.scrollWheel(with: trackpadEvent(dx: -20, phase: .began, time: 100))
            let previews = scrollDescendants(sidebar).compactMap { $0 as? SidebarView }
            #expect(previews.map(\.spaceShown) == [2])
            for preview in previews {
                let page = try #require(preview.superview)
                let viewport = try #require(page.superview)
                let current = try #require(viewport.subviews.compactMap { $0 as? NSStackView }.first)
                #expect(viewport.bounds.width == width - 16)
                #expect(current.frame.width == viewport.bounds.width)
                #expect(page.frame.width == viewport.bounds.width)
                #expect(page.frame == viewport.bounds.offsetBy(dx: width, dy: 0))
                let position = page.frame.minX + CGFloat(try #require(page.layer?.transform.m41))
                let currentPosition = CGFloat(try #require(current.layer?.transform.m41))
                #expect(abs(position - currentPosition) == width)
                #expect(abs(position - currentPosition) - page.frame.width == 16)
                #expect(!page.bounds.offsetBy(dx: position, dy: 0).intersects(current.frame.offsetBy(dx: currentPosition, dy: 0)))
                #expect(page.layer?.masksToBounds == true)
            }
            for sign: Int32 in [-1, 1] {
                for extra: Int32 in [-2, 0, 2] {
                    sidebar.showSpace(at: 1)
                    sidebar.scrollWheel(with: trackpadEvent(dx: sign * (Int32(width) + extra), phase: .began, time: 101))
                    sidebar.scrollWheel(with: trackpadEvent(dx: 0, phase: .ended, time: 101.200))
                    #expect(sidebar.spaceShown == (extra > 0 ? (sign < 0 ? 2 : 0) : 1))
                }
            }
        }
    }
}

@Test @MainActor
func resizingAndResettingCancelTheActiveGestureUntilTheNextBegin() {
    let spaces = (0..<3).map { SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil, favorites: [], pinned: [], today: []) }
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: spaces))
    sidebar.showSpace(at: 1)
    let container = SidebarContainerView(sidebar: sidebar, page: NSView())
    container.frame = NSRect(x: 0, y: 0, width: 1100, height: 720)
    container.layoutSubtreeIfNeeded()
    for resetting in [false, true] {
        sidebar.scrollWheel(with: trackpadEvent(dx: -20, phase: .began, time: 100))
        #expect(scrollDescendants(sidebar).contains { $0 is SidebarView })
        if resetting { container.resizeHandle.resetWidth() }
        else { container.resizeHandle.sidebarWidth = 500 }
        #expect(!scrollDescendants(sidebar).contains { $0 is SidebarView })
        sidebar.scrollWheel(with: trackpadEvent(dx: -500, phase: .changed, time: 100.010))
        sidebar.scrollWheel(with: trackpadEvent(dx: 0, phase: .ended, time: 100.050))
        #expect(sidebar.spaceShown == 1)
        sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: .began, time: 101))
        sidebar.scrollWheel(with: trackpadEvent(dx: 0, phase: .ended, time: 101.050))
        #expect(sidebar.spaceShown == 2)
        sidebar.showSpace(at: 1)
    }
}

@Test @MainActor
func neighborPreviewsKeepLiveContentWithoutLayerImagesAndRefuseFocus() throws {
    _ = NSApplication.shared
    let tab = Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "tab", title: "Neighbor row", url: nil, depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)
    let favorite = Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "favorite", title: "Favorite", url: nil, depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)
    let spaces = (0..<3).map {
        SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil, favorites: [favorite], pinned: [tab], today: [])
    }
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: spaces))
    sidebar.showSpace(at: 1)
    let list = try #require(scrollDescendants(sidebar).compactMap { $0 as? SidebarScrollView }.first)
    list.reduceMotion = { true }
    #expect(sidebar.selectRow(id: tab.id))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 240, height: 720), styleMask: [], backing: .buffered, defer: false)
    window.contentView = sidebar
    defer { window.contentView = nil }
    sidebar.layoutSubtreeIfNeeded()
    while sidebar.prebuildScrollPages() {}
    sidebar.scrollWheel(with: trackpadEvent(dx: -120, phase: .began, time: 100))
    let previews = scrollDescendants(sidebar).compactMap { $0 as? SidebarView }
    #expect(previews.count == 2)
    for preview in previews {
        let page = try #require(preview.superview)
        let viewport = try #require(page.superview)
        #expect(viewport.isDescendant(of: sidebar))
        #expect(preview.isDescendant(of: viewport))
        #expect(preview.window === window)
        #expect(!preview.isHiddenOrHasHiddenAncestor)
        #expect(preview.hitTest(.zero) == nil)
        let descendants = scrollDescendants(preview)
        let heading = try #require(descendants.compactMap { $0 as? NSTextField }.first { $0.stringValue == "Space \(preview.spaceShown)" })
        #expect(!heading.isHiddenOrHasHiddenAncestor)
        let row = try #require(descendants.compactMap { $0 as? SidebarRowView }.first)
        #expect(!row.isHiddenOrHasHiddenAncestor)
        #expect(!row.acceptsFirstResponder)
        #expect(!row.canBecomeKeyView)
        #expect(!row.becomeFirstResponder())
        #expect(descendants.contains { $0 is FavoriteTile })
        for control in descendants.compactMap({ $0 as? NSControl }) {
            #expect(control.refusesFirstResponder)
        }
        var layers = [try #require(page.layer)]
        while let layer = layers.popLast() {
            #expect(layer.contents == nil)
            layers.append(contentsOf: layer.sublayers ?? [])
        }
    }
}

@Test @MainActor
func neighborPreviewsContributeNothingToTheWindowAccessibilityTree() async throws {
    _ = NSApplication.shared
    let tab = Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "tab", title: "Current tab", url: "https://example.com", depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)
    let spaces = (0..<3).map { SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil, favorites: [], pinned: $0 == 1 ? [tab] : [], today: []) }
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: spaces))
    sidebar.showSpace(at: 1)
    #expect(sidebar.selectRow(id: tab.id))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 240, height: 720), styleMask: [], backing: .buffered, defer: false)
    window.contentView = sidebar
    defer { window.contentView = nil }
    sidebar.layoutSubtreeIfNeeded()
    func descendants(_ element: NSAccessibilityProtocol) -> [NSAccessibilityProtocol] {
        let children = NSAccessibility.unignoredChildren(from: element.accessibilityChildren() ?? []).compactMap { $0 as? NSAccessibilityProtocol }
        return children + children.flatMap { descendants($0) }
    }
    func view(_ element: NSAccessibilityProtocol) -> NSView? {
        (element as? NSView) ?? (element as? NSCell)?.controlView
    }
    let before = descendants(window)
    #expect(before.filter { view($0)?.accessibilityLabel() == "Edit URL" }.count == 1)
    let buttons = before.filter { $0.accessibilityRole() == .button }
    for name in ["Copy Link", "Site controls"] {
        #expect(buttons.filter { view($0)?.accessibilityLabel() == name }.count == 1)
    }
    #expect(buttons.count == spaces.count + 8)
    try await waitUntil { sidebar.canPublishAutoArchive }
    while sidebar.prebuildScrollPages() {}
    let previews = scrollDescendants(sidebar).compactMap { $0 as? SidebarView }
    #expect(previews.count == 2)
    for phase: CGScrollPhase? in [nil, .began] {
        if let phase { sidebar.scrollWheel(with: trackpadEvent(dx: -20, phase: phase, time: 100)) }
        let elements = descendants(window)
        #expect(elements.filter { view($0)?.accessibilityLabel() == "Edit URL" }.count == 1)
        #expect(elements.filter { $0.accessibilityRole() == .button }.count == buttons.count)
        for element in elements {
            guard let view = view(element) else { continue }
            #expect(!previews.contains { view === $0 || view.isDescendant(of: $0) })
        }
    }
}

@MainActor
func scrollTestSnapshot(spaces: Int = 3) -> WorkspaceSnapshot {
    WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: (0..<spaces).map {
        SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil,
                      favorites: [Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "favorite-\($0)", title: "Favorite", url: nil, depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)],
                      pinned: [Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "tab-\($0)", title: "Tab \($0)", url: nil, depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)], today: [])
    })
}

@MainActor
private func scrollTestWindow(spaces: Int = 3) -> (NSWindow, SidebarView) {
    _ = NSApplication.shared
    let sidebar = SidebarView(snapshot: scrollTestSnapshot(spaces: spaces))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 240, height: 720), styleMask: [], backing: .buffered, defer: false)
    window.contentView = sidebar
    sidebar.layoutSubtreeIfNeeded()
    window.displayIfNeeded()
    return (window, sidebar)
}

@Test @MainActor
func outgoingPageStaysOutsideViewportWhileSettleCleanupIsDelayed() async throws {
    let (window, sidebar) = scrollTestWindow(spaces: 2)
    defer { window.orderOut(nil); window.contentView = nil }
    let clockLayer = try #require(sidebar.layer)
    clockLayer.speed = 0
    clockLayer.timeOffset = 1
    let scroll = try #require(scrollDescendants(sidebar).compactMap { $0 as? NSScrollView }.first)
    scroll.scrollWheel(with: trackpadEvent(dx: -360, phase: .began, time: 100))
    scroll.scrollWheel(with: trackpadEvent(dx: 0, phase: .ended, time: 100.020))
    window.displayIfNeeded()
    CATransaction.flush()
    let outgoing = try #require(scrollDescendants(sidebar).compactMap { $0 as? SidebarView }.first)
    let page = try #require(outgoing.superview)
    let parked = page.frame.origin
    page.setFrameOrigin(NSPoint(x: parked.x + 1, y: parked.y))
    page.setFrameOrigin(parked)
    window.display()
    CATransaction.flush()
    #expect(page.layer?.transform.m41 == 0)
    let spring = try #require(page.layer?.animation(forKey: "space.scroll") as? CASpringAnimation)
    #expect(spring.fillMode == .both)
    clockLayer.timeOffset += spring.duration * 1.25
    window.displayIfNeeded()
    CATransaction.flush()
    #expect(page.superview != nil)
    #expect(try page.frame.minX + #require(page.layer?.presentation()).transform.m41 <= -224)
    clockLayer.timeOffset = 0
    clockLayer.beginTime = 0
    clockLayer.speed = 1
    CATransaction.flush()
    try await waitUntil { page.superview == nil }
    #expect(sidebar.spaceShown == 1)
}

@Test @MainActor
func followPositionsSurviveWindowLayerTreeUpdates() async throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.orderOut(nil); window.contentView = nil }
    sidebar.showSpace(at: 1)
    while sidebar.prebuildScrollPages() {}
    sidebar.scrollWheel(with: trackpadEvent(dx: -80, phase: .began, time: 100))
    sidebar.layoutSubtreeIfNeeded()
    window.display()
    CATransaction.flush()
    try await waitUntil {
        scrollDescendants(sidebar).compactMap { $0 as? SidebarView }.allSatisfy { preview in
            preview.superview?.layer?.presentation()?.transform.m41 == -40
        }
    }
    let previews = scrollDescendants(sidebar).compactMap { $0 as? SidebarView }
    #expect(previews.count == 2)
    for preview in previews {
        let page = try #require(preview.superview)
        #expect(page.frame.minX == CGFloat(preview.spaceShown - sidebar.spaceShown) * 240)
        #expect(try #require(page.layer?.presentation()).transform.m41 == -40)
        let viewport = try #require(page.superview)
        let current = try #require(viewport.subviews.compactMap { $0 as? NSStackView }.first)
        #expect(current.layer?.transform.m41 == -40)
        #expect(try #require(current.layer?.presentation()).transform.m41 == -40)
    }
}

@Test @MainActor
func wheelSlidesChainAndTrackpadTakesOverThePresentedOffset() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    let first = state.handle(.init(dx: -2, time: 100), index: 0, count: 3, pitch: 240, wheelPausedUntil: &statePause)
    #expect(first == .settle(index: 1, offset: 0, switched: true))
    let paused = state.handle(.init(dx: -2, time: 100.249), index: 1, count: 3, pitch: 240, presentationOffset: 70, wheelPausedUntil: &statePause)
    #expect(paused == .ignored)
    let chained = state.handle(.init(dx: -2, time: 100.250), index: 1, count: 3, pitch: 240, presentationOffset: 64, wheelPausedUntil: &statePause)
    #expect(chained == .settle(index: 2, offset: 64, switched: true))
    let takeover = state.handle(.init(dx: -20, phase: .began, time: 100.260), index: 2, count: 3, pitch: 240, presentationOffset: 304, wheelPausedUntil: &statePause)
    #expect(takeover == .follow(294))
    let continued = state.handle(.init(dx: -20, phase: .changed, time: 100.280), index: 2, count: 3, pitch: 240, presentationOffset: 0, wheelPausedUntil: &statePause)
    #expect(continued == .follow(284))
}

@Test @MainActor
func wheelDoesNotLeaveLibraryOutwardAndPullsAtTheLastSpace() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    #expect(state.handle(.init(dx: 2, time: 100), index: -1, count: 3, pitch: 240, wheelPausedUntil: &statePause) == .ignored)
    #expect(state.handle(.init(dx: -2, time: 100.100), index: 2, count: 3, pitch: 240, presentationOffset: 20, wheelPausedUntil: &statePause) == .pull)
    #expect(state.handle(.init(dx: 2, time: 100.200), index: 2, count: 3, pitch: 240, presentationOffset: 20, wheelPausedUntil: &statePause) == .ignored)
}

@Test @MainActor
func trackpadPastLastSpaceOpensCreationAtTheFollowedThreshold() {
    for distance in [328.0, 330, 332] {
        var scrollPause = -Double.infinity
        var scroll = SpaceScrollState()
        _ = scroll.handle(.init(dx: -distance, phase: .began, time: 0), index: 2, count: 3, pitch: 240, wheelPausedUntil: &scrollPause)
        let result = scroll.handle(.init(dx: 0, phase: .ended, time: 0.2), index: 2, count: 3, pitch: 240, wheelPausedUntil: &scrollPause)
        #expect(result == .settle(index: distance >= 330 ? 3 : 2, offset: SpaceScrollState.rubberBand(-distance / 2), switched: distance >= 330))
    }
}

@MainActor
private func currentScrollColumn(_ sidebar: SidebarView) throws -> NSView {
    let header = try #require(scrollDescendants(sidebar).compactMap { $0 as? NSTextField }.first { $0.stringValue == "Space \(sidebar.spaceShown)" })
    return try #require(header.superview?.superview)
}

@MainActor
private func installPresentedOffset(_ offset: CGFloat, on view: NSView) async throws {
    let animation = CABasicAnimation(keyPath: "transform.translation.x")
    animation.fromValue = offset
    animation.toValue = offset
    animation.duration = 60
    view.layer?.transform = CATransform3DIdentity
    view.layer?.add(animation, forKey: "space.scroll")
    CATransaction.flush()
    try await waitUntil { view.layer?.presentation()?.transform.m41 == offset }
    #expect(try #require(view.layer?.presentation()).transform.m41 == offset)
    #expect(view.layer?.transform.m41 == 0)
}

@Test @MainActor
func wheelViewSlidesAndChainsFromPresentationRatherThanModel() async throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.orderOut(nil); window.contentView = nil }
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    #expect(sidebar.spaceShown == 1)
    let current = try currentScrollColumn(sidebar)
    try await waitUntil { current.layer?.animation(forKey: "space.scroll") != nil }
    let first = try #require(current.layer?.animation(forKey: "space.scroll") as? CASpringAnimation)
    #expect(first.fromValue as? Double == 240)
    #expect(first.toValue as? Double == 0)
    #expect(abs(first.stiffness - pow(2 * .pi / SidebarMetrics.spaceSwitchResponse, 2)) < 0.000001)
    try await installPresentedOffset(64, on: current)
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100.250))
    #expect(sidebar.spaceShown == 2)
    try await waitUntil { current.layer?.animation(forKey: "space.scroll") != nil }
    let chained = try #require(try currentScrollColumn(sidebar).layer?.animation(forKey: "space.scroll") as? CASpringAnimation)
    #expect(chained.fromValue as? Double == 304)
    #expect(chained.toValue as? Double == 0)
}

@Test @MainActor
func wheelPullKeepsThePresentedOffsetUntilItsFirstFrame() async throws {
    let (window, sidebar) = scrollTestWindow(spaces: 2)
    defer { window.contentView = nil }
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    #expect(sidebar.spaceShown == 1)
    let current = try currentScrollColumn(sidebar)
    try await waitUntil { current.layer?.animation(forKey: "space.scroll") != nil }
    try await installPresentedOffset(64, on: current)

    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100.250))

    #expect(current.layer?.animation(forKey: "space.scroll") == nil)
    #expect(current.layer?.transform.m41 == 64)
}

@Test @MainActor
func trackpadViewTakesOverAWheelSlideAtItsPresentedOffset() async throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.orderOut(nil); window.contentView = nil }
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    let current = try currentScrollColumn(sidebar)
    try await waitUntil { current.layer?.animation(forKey: "space.scroll") != nil }
    window.displayIfNeeded()
    try await installPresentedOffset(64, on: current)
    sidebar.scrollWheel(with: trackpadEvent(dx: -20, phase: .began, time: 100.050))
    let followed = try currentScrollColumn(sidebar)
    #expect(followed.layer?.transform.m41 == 54)
    #expect(followed.layer?.animation(forKey: "space.scroll") == nil)
    #expect(sidebar.spaceShown == 1)
    try await Task.sleep(for: .milliseconds(50))
    #expect(followed.layer?.transform.m41 == 54)
    #expect(scrollDescendants(sidebar).contains { $0 is SidebarView })
}

@Test @MainActor
func wheelSpringUsesThePreparationTransactionAndAnExplicitStart() throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.contentView = nil }
    sidebar.showSpaceWithoutNotification(id: "space-2")
    let trace = SpaceWheelMotionTrace()
    var expire: (@MainActor @Sendable () -> Void)?
    trace.schedule = { delay, action in
        #expect(delay == 2)
        expire = action
    }
    sidebar.wheelMotionTrace = trace
    var sampledLook = false
    sidebar.onLookChanged = { _, _, _, _ in
        if !sampledLook && trace.marks.contains(where: { $0["name"] as? String == "prepareScrollPages-end" }) {
            sampledLook = true
            trace.mark("look-work-completed")
        }
    }
    let before = CACurrentMediaTime()
    sidebar.scrollWheel(with: trackpadEvent(dx: 2, phase: nil, time: 100))
    let after = CACurrentMediaTime()
    let layer = try #require(try currentScrollColumn(sidebar).layer)
    let spring = try #require(layer.animation(forKey: "space.scroll") as? CASpringAnimation)
    #expect(spring.beginTime >= layer.convertTime(before, from: nil))
    #expect(spring.beginTime <= layer.convertTime(after, from: nil))
    #expect(spring.fromValue as? Double == -240)
    #expect(spring.fillMode == .both)
    #expect(layer.transform.m41 == -240)
    let expected = ["prepareScrollPages-end", "look-work-completed", "animation-start", "spring-committed"]
    #expect(trace.marks.compactMap { $0["name"] as? String }.filter { expected.contains($0) } == expected)
    #expect(!window.isVisible)
    let expireTrace = try #require(expire)
    expireTrace()
    #expect(trace.marks.last?["detail"] as? String == "trace-deadline")
    sidebar.finishScrollPresentation()
}

@Test(arguments: ["update", "selection", "close", "trackpad"]) @MainActor
func storeRepliesKeepTheSpaceSpringAndApplyLatestRowsAfterLanding(route: String) async throws {
    for changed in [false, true] {
        let (window, sidebar) = scrollTestWindow()
        defer { window.contentView = nil }
        if route == "trackpad" {
            sidebar.scrollWheel(with: trackpadEvent(dx: -360, phase: .began, time: 100))
            sidebar.scrollWheel(with: trackpadEvent(dx: 0, phase: .ended, time: 100.02))
        } else {
            sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
        }
        let column = try currentScrollColumn(sidebar)
        try await waitUntil { column.layer?.animation(forKey: "space.scroll") != nil }
        let spring = try #require(column.layer?.animation(forKey: "space.scroll") as? CASpringAnimation)
        var reply = scrollTestSnapshot()
        reply.shownSpaceId = "space-1"
        if changed { reply.spaces[1].pinned[0].title = "Changed after landing" }
        switch route {
        case "selection": sidebar.applySelection(snapshot: reply)
        case "close": sidebar.applyClose(id: "tab-0", snapshot: reply)
        default: sidebar.update(snapshot: reply)
        }
        sidebar.showSpaceWithoutNotification(id: "space-1")
        let retained = try #require(column.layer?.animation(forKey: "space.scroll") as? CASpringAnimation)
        #expect(retained.fromValue as? Double == spring.fromValue as? Double)
        #expect(retained.duration == spring.duration)
        let titleWhileMoving = scrollDescendants(sidebar).compactMap { $0 as? SidebarRowView }
            .first { $0.row.id == "tab-1" }?.row.title
        #expect(titleWhileMoving == "Tab 1")
        try await waitUntil { column.layer?.animation(forKey: "space.scroll") == nil }
        #expect(column.layer?.transform.m41 == 0)
        #expect(sidebar.spaceShown == 1)
        let titleAfterLanding = scrollDescendants(sidebar).compactMap { $0 as? SidebarRowView }
            .first { $0.row.id == "tab-1" }?.row.title
        #expect(titleAfterLanding == (changed ? "Changed after landing" : "Tab 1"))
        #expect(!window.isVisible)
    }
}

@Test(arguments: [false, true]) @MainActor
func firstFollowAttachesOnlyTheExposedSideIfIdlePrebuildHasNotRun(prebuild: Bool) throws {
    let (window, sidebar) = scrollTestWindow(spaces: 4)
    defer { window.contentView = nil }
    sidebar.showSpaceWithoutNotification(id: "space-2")
    if prebuild { while sidebar.prebuildScrollPages() {} }
    let trace = SpaceWheelMotionTrace()
    sidebar.wheelMotionTrace = trace
    trace.begin("follow")
    let before = scrollDescendants(sidebar).compactMap { $0 as? SidebarView }
    #expect(before.map(\.spaceShown).sorted() == (prebuild ? [1, 3] : []))
    sidebar.scrollWheel(with: trackpadEvent(dx: -20, phase: .began, time: 100))
    let sources = trace.marks.filter { $0["name"] as? String == "preview-source" }
        .compactMap { $0["detail"] as? String }
    #expect(sources == (prebuild ? [] : ["cold"]))
    let followed = scrollDescendants(sidebar).compactMap { $0 as? SidebarView }
    #expect(followed.map(\.spaceShown).sorted() == (prebuild ? [1, 3] : [3]))
    #expect(!sidebar.prebuildScrollPages())
    #expect(!window.isVisible)
    trace.finish("offscreen-follow")
}

@Test @MainActor
func idlePrebuildWaitsForLiveResizeToEnd() async throws {
    final class ResizeWindow: NSWindow {
        var resizing = true
        override var inLiveResize: Bool { resizing }
    }
    _ = NSApplication.shared
    let sidebar = SidebarView(snapshot: scrollTestSnapshot())
    let window = ResizeWindow(contentRect: NSRect(x: 0, y: 0, width: 240, height: 720),
                              styleMask: [.resizable], backing: .buffered, defer: false)
    window.contentView = sidebar
    defer { window.contentView = nil }
    sidebar.showSpaceWithoutNotification(id: "space-1")
    window.setContentSize(NSSize(width: 240, height: 800))
    sidebar.layoutSubtreeIfNeeded()
    await withCheckedContinuation { (turn: CheckedContinuation<Void, Never>) in
        DispatchQueue.main.async { turn.resume() }
    }

    #expect(!sidebar.prebuildScrollPages())
    #expect(!scrollDescendants(sidebar).contains { $0 is SidebarView })

    sidebar.viewDidEndLiveResize()
    window.resizing = false
    try await waitUntil {
        scrollDescendants(sidebar).compactMap { ($0 as? SidebarView)?.spaceShown }.sorted() == [0, 2]
    }
}

@Test @MainActor
func previewPrebuildWaitsForTheUsablePageAndTheEndOfADrag() throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.contentView = nil }
    sidebar.showSpaceWithoutNotification(id: "space-1")
    sidebar.dragReduceMotion = { true }
    var loading = true
    var readinessChecks = 0
    sidebar.scrollPreviewsReady = { spaceID in
        #expect(spaceID == "space-1")
        readinessChecks += 1
        return !loading
    }
    #expect(!sidebar.prebuildScrollPages())
    #expect(readinessChecks == 1)

    let frame = try #require(sidebar.rowFrameForCheck("tab-1"))
    let origin = NSPoint(x: frame.midX, y: frame.midY)
    try #require(sidebar.beginDragForCheck(id: "tab-1", at: origin))
    sidebar.moveDragForCheck(to: NSPoint(x: origin.x + 5, y: origin.y))
    try #require(sidebar.dragStateForCheck.active)
    loading = false
    #expect(!sidebar.prebuildScrollPages())
    #expect(readinessChecks == 1)

    sidebar.cancelOperation(nil)
    #expect(sidebar.prebuildScrollPages())
    #expect(readinessChecks == 2)
}

@Test @MainActor
func attachedPagesRefreshOnlyTheChangedNeighbourInIdleTime() {
    let (window, sidebar) = scrollTestWindow(spaces: 4)
    defer { window.contentView = nil }
    sidebar.showSpaceWithoutNotification(id: "space-2")
    while sidebar.prebuildScrollPages() {}
    let trace = SpaceWheelMotionTrace()
    sidebar.wheelMotionTrace = trace
    trace.begin("refresh")
    var reply = scrollTestSnapshot(spaces: 4)
    reply.spaces[0].pinned[0].title = "Offscreen update"
    reply.spaces[3].pinned[0].title = "Neighbour update"
    sidebar.update(snapshot: reply)
    while sidebar.prebuildScrollPages() {}
    sidebar.scrollWheel(with: trackpadEvent(dx: -20, phase: .began, time: 100))
    let previews = trace.marks.filter { $0["name"] as? String == "preview-source" }
    let refreshed = trace.marks.filter { $0["name"] as? String == "preview-refresh" }
    #expect(previews.isEmpty)
    #expect(refreshed.compactMap { $0["detail"] as? String } == ["index=3"])
    trace.finish("one-neighbour-refresh")
}

@Test @MainActor
func interruptingASpringAppliesThePendingSnapshotBeforeResolvingTheTargetSpace() throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.contentView = nil }
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    var reply = scrollTestSnapshot()
    reply.spaces.removeFirst()
    reply.shownSpaceId = "space-1"
    sidebar.update(snapshot: reply)
    sidebar.showSpaceWithoutNotification(id: "space-2")
    #expect(sidebar.spaceShown == 1)
    #expect(scrollDescendants(sidebar).compactMap { $0 as? SidebarRowView }.contains { $0.row.id == "tab-2" })
    #expect(!window.isVisible)
}

@Test @MainActor
func aReindexedSpaceAcknowledgementKeepsTheSpringOnTheSameSpaceID() async throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.contentView = nil }
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    let column = try currentScrollColumn(sidebar)
    try await waitUntil { column.layer?.animation(forKey: "space.scroll") != nil }
    var reply = scrollTestSnapshot()
    reply.spaces.removeFirst()
    reply.shownSpaceId = "space-1"
    sidebar.update(snapshot: reply)
    sidebar.showSpaceWithoutNotification(id: reply.shownSpaceId!)
    #expect(column.layer?.animation(forKey: "space.scroll") != nil)
    sidebar.finishScrollPresentation()
    #expect(sidebar.spaceShown == 0)
    #expect(scrollDescendants(sidebar).compactMap { $0 as? SidebarRowView }.contains { $0.row.id == "tab-1" })
    #expect(!window.isVisible)
}

@Test(arguments: ["created", "restore"]) @MainActor
func laterSnapshotsDoNotDiscardHeldReplySideEffects(reply: String) throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.contentView = nil }
    if reply == "created" {
        sidebar.setCreateSpaceOpen(true)
        sidebar.checkTypeSpaceName("New space")
        #expect(sidebar.checkSubmitSpaceName())
        #expect(sidebar.checkCreateSpace.submitting)
        sidebar.setCreateSpaceOpen(false)
    }
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    var next = scrollTestSnapshot()
    next.shownSpaceId = "space-2"
    if reply == "created" { sidebar.applyCreatedSpace(snapshot: next) }
    else { sidebar.applyRestore(snapshot: next) }
    sidebar.update(snapshot: next)
    sidebar.finishScrollPresentation()
    #expect(!sidebar.checkCreateSpace.submitting)
    #expect(sidebar.spaceShown == 2)
    #expect(!sidebar.libraryOpen)
    #expect(!window.isVisible)
}

@Test @MainActor
func detachingTheWindowAppliesHeldRowsWithoutWaitingForAnimationCompletion() throws {
    let (window, sidebar) = scrollTestWindow()
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    var next = scrollTestSnapshot()
    next.spaces[1].pinned[0].title = "Closed window reply"
    sidebar.update(snapshot: next)
    window.contentView = nil
    #expect(scrollDescendants(sidebar).compactMap { $0 as? SidebarRowView }.contains { $0.row.title == "Closed window reply" })
    #expect(!window.isVisible)
}

@Test @MainActor
func widthChangeDrainsSnapshotsAfterLayoutAndKeepsLaterRepliesOrdered() async throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.contentView = nil }
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    var next = scrollTestSnapshot()
    next.spaces[1].pinned[0].title = "First held reply"
    sidebar.update(snapshot: next)
    sidebar.frame.size.width += 20
    sidebar.layoutSubtreeIfNeeded()
    next.spaces[1].pinned[0].title = "Last held reply"
    sidebar.update(snapshot: next)
    #expect(!scrollDescendants(sidebar).compactMap { $0 as? SidebarRowView }.contains { $0.row.title == "Last held reply" })
    try await waitUntil { scrollDescendants(sidebar).compactMap { $0 as? SidebarRowView }.contains { $0.row.title == "Last held reply" } }
    #expect(!window.isVisible)
}

@Test @MainActor
func aDrainPausedByAnotherGestureDoesNotBlockTheNextWidthChange() async throws {
    let (window, sidebar) = scrollTestWindow()
    defer { window.contentView = nil }
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    var reply = scrollTestSnapshot()
    reply.spaces[1].pinned[0].title = "First width reply"
    sidebar.update(snapshot: reply)
    sidebar.frame.size.width += 20
    sidebar.layoutSubtreeIfNeeded()
    sidebar.scrollWheel(with: trackpadEvent(dx: -20, phase: .began, time: 100.3))
    await withCheckedContinuation { continuation in
        DispatchQueue.main.async { continuation.resume() }
    }
    sidebar.frame.size.width += 20
    sidebar.layoutSubtreeIfNeeded()
    reply.spaces[1].pinned[0].title = "Second width reply"
    sidebar.update(snapshot: reply)
    await withCheckedContinuation { continuation in
        DispatchQueue.main.async { continuation.resume() }
    }
    #expect(scrollDescendants(sidebar).compactMap { $0 as? SidebarRowView }.contains { $0.row.title == "Second width reply" })
    #expect(!window.isVisible)
}

@Test @MainActor
func drawnMeasurementRowIsVisibleInsideTheActualSpaceColumnAndRendersItsPattern() throws {
    let (window, sidebar) = scrollTestWindow(spaces: 6)
    defer { window.contentView = nil }
    let row = SpaceWheelDrawnRow()
    sidebar.wheelDrawnRow = row
    sidebar.update(snapshot: scrollTestSnapshot(spaces: 6))
    sidebar.showSpaceWithoutNotification(id: "space-4")
    sidebar.layoutSubtreeIfNeeded()
    let rect = sidebar.checkSpaceWheelDrawnRect
    #expect(rect.width == 224 && rect.height == 4)
    #expect(row.window === window && !row.isHiddenOrHasHiddenAncestor)
    #expect(row.visibleRect.contains(row.bounds))
    let column = try #require(row.superview)
    let bitmap = try #require(column.bitmapImageRepForCachingDisplay(in: row.frame))
    column.cacheDisplay(in: row.frame, to: bitmap)
    for x in 0..<Int(row.bounds.width) {
        let pixel = Int((Double(x) + 0.5) * Double(bitmap.pixelsWide) / row.bounds.width)
        let color = try #require(bitmap.colorAt(x: pixel, y: bitmap.pixelsHigh / 2)?.usingColorSpace(.deviceRGB))
        #expect((color.blueComponent >= 0.5) == SpaceWheelDrawnPattern.white(space: 4, x: x))
    }
    #expect(row.drawCount > 0 && row.lastDrawnSpace == 4)
    let diagnostics = sidebar.checkSpaceWheelDrawnDiagnostics
    #expect(diagnostics["hidden"] as? Bool == false)
    #expect(diagnostics["last_drawn_space"] as? Int == 4)
    #expect(diagnostics["window_visible"] as? Bool == false)
    sidebar.scrollWheel(with: trackpadEvent(dx: -2, phase: nil, time: 100))
    let outgoing = try #require(scrollDescendants(sidebar).compactMap { $0 as? SpaceWheelDrawnRow }.first { $0.space == 4 })
    #expect(outgoing !== row)
    #expect(outgoing.convert(outgoing.bounds, to: nil) == rect.offsetBy(dx: -sidebar.bounds.width, dy: 0))
    #expect(!window.isVisible)
}

@Test @MainActor
func zeroDeltaGestureBeginsTakeOverAtTheFirstHorizontalMotion() {
    var statePause = -Double.infinity
    var state = SpaceScrollState()
    #expect(state.handle(.init(dx: 0, phase: .began, time: 100), index: 1, count: 3,
                         pitch: 240, presentationOffset: 100, wheelPausedUntil: &statePause) == .vertical)
    #expect(state.handle(.init(dx: -20, phase: .changed, time: 100.020), index: 1, count: 3,
                         pitch: 240, presentationOffset: 64, wheelPausedUntil: &statePause) == .follow(54))
}

@Test @MainActor
func trackpadTakeoverDoesNotRubberBandThePresentedOffsetTwice() {
    for (index, offset) in [(0, 30.0), (2, -30.0)] {
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        let action = state.handle(.init(dx: 0.000001, phase: .began, time: 100), index: index, count: 3,
                                  pitch: 240, presentationOffset: offset, wheelPausedUntil: &statePause)
        guard case .follow(let position) = action else { Issue.record("Expected a follow"); continue }
        #expect(abs(position - offset) < 0.000001)
    }
}

// U27c: the Spaces pane's Natural / Reversed setting (D3). Natural is today's behaviour exactly;
// Reversed turns the final paging direction around for every device. The setting is applied once
// at the start of the pipeline, so the wheel's system-inversion cancellation and the trackpad's
// own sign are both already in the event by the time it is turned around.

@Test @MainActor
func theDirectionSettingSwapsTheWheelForBothInversionStates() {
    for inverted in [false, true] {
        var naturalPause = -Double.infinity
        var natural = SpaceScrollState()
        var reversedPause = -Double.infinity
        var reversed = SpaceScrollState()
        let n = natural.handle(.init(dx: -2, inverted: inverted, time: 0), index: 1, count: 3,
                               pitch: 180, direction: .natural, wheelPausedUntil: &naturalPause)
        let r = reversed.handle(.init(dx: -2, inverted: inverted, time: 0), index: 1, count: 3,
                                pitch: 180, direction: .reversed, wheelPausedUntil: &reversedPause)
        // Natural keeps the existing rule: a wheel that arrived inverted was cancelled in the
        // pixel the event carries, so the same physical turn pages either way.
        #expect(n == .settle(index: inverted ? 0 : 2, offset: 0, switched: true))
        #expect(r == .settle(index: inverted ? 2 : 0, offset: 0, switched: true))
    }
}

@Test @MainActor
func theDirectionSettingTurnsTheWheelTheOtherWayAtEitherEnd() {
    // Reversed at the first space still goes to the Library, and at the last to creation, because
    // the whole pipeline is turned around rather than the neighbours being relabelled: a wheel
    // that reads leftward under Natural reads rightward here.
    var reversedPause = -Double.infinity
    var reversed = SpaceScrollState()
    #expect(reversed.handle(.init(dx: -2, time: 0), index: 0, count: 3, pitch: 180, direction: .reversed, wheelPausedUntil: &reversedPause)
        == .settle(index: -1, offset: 0, switched: true))
    reversedPause = -Double.infinity
    reversed = SpaceScrollState()
    #expect(reversed.handle(.init(dx: 2, time: 0), index: 2, count: 3, pitch: 180, direction: .reversed, wheelPausedUntil: &reversedPause) == .pull)
    reversedPause = -Double.infinity
    reversed = SpaceScrollState()
    #expect(reversed.handle(.init(dx: -2, time: 0), index: 2, count: 3, pitch: 180, direction: .reversed, wheelPausedUntil: &reversedPause)
        == .settle(index: 1, offset: 0, switched: true))
}

@Test @MainActor
func theDirectionSettingSwapsTheTrackpadFollowAndRelease() {
    for direction in [SpaceScrollDirection.natural, .reversed] {
        let sign = direction == .natural ? 1.0 : -1.0
        // The same events for both: Reversed turns this one motion the other way.
        var statePause = -Double.infinity
        var state = SpaceScrollState()
        let first = state.handle(.init(dx: -4, phase: .began, time: 0), index: 1, count: 3,
                                 pitch: 180, direction: direction, wheelPausedUntil: &statePause)
        let next = state.handle(.init(dx: -8, phase: .changed, time: 0.010), index: 1, count: 3,
                                pitch: 180, direction: direction, wheelPausedUntil: &statePause)
        #expect(first == .follow(-2 * sign))
        #expect(next == .follow(-6 * sign))
        let release = state.handle(.init(dx: -40, phase: .ended, time: 0.020), index: 1, count: 3,
                                   pitch: 180, direction: direction, wheelPausedUntil: &statePause)
        // Natural: the gesture releases to the next space. Reversed: to the previous one.
        #expect(release == .settle(index: direction == .natural ? 2 : 0, offset: -26 * sign, switched: true))
    }
}

@Test @MainActor
func theDirectionSettingLeavesVerticalScrollingAlone() {
    var reversedPause = -Double.infinity
    var reversed = SpaceScrollState()
    #expect(reversed.handle(.init(dx: 1, dy: 4, phase: .changed, time: 0), index: 1, count: 3,
                            pitch: 180, direction: .reversed, wheelPausedUntil: &reversedPause) == .vertical)
    #expect(reversed.handle(.init(dx: 1, dy: 4, time: 0.010), index: 1, count: 3,
                            pitch: 180, direction: .reversed, wheelPausedUntil: &reversedPause) == .vertical)
}
