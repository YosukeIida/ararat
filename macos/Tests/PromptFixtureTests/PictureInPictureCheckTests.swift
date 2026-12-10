import AppKit
import AraratKit
import Testing
@testable import Ararat

@Test func pictureInPictureDepartureAcceptsBackgroundPauseOnlyForSilentVideo() {
    var silent: [String: Any] = ["visibility": "hidden", "paused": true, "in_pip": false, "entries": 0, "exits": 0]
    #expect(PictureInPictureCheck.matchesAwayPlayback(silent, expectsPiP: false))
    silent["entries"] = 1
    #expect(!PictureInPictureCheck.matchesAwayPlayback(silent, expectsPiP: false))

    var audible: [String: Any] = ["paused": true, "in_pip": true, "entries": 1, "exits": 0]
    #expect(!PictureInPictureCheck.matchesAwayPlayback(audible, expectsPiP: true))
    audible["paused"] = false
    #expect(PictureInPictureCheck.matchesAwayPlayback(audible, expectsPiP: true))
}

@Test func pictureInPictureProbeRequiresMatchingWindowAndOpener() {
    let row: [String: Any] = [kCGWindowOwnerPID as String: Int32(123), kCGWindowNumber as String: 4,
                              kCGWindowBounds as String: ["X": 20, "Y": 40, "Width": 420, "Height": 280], kCGWindowLayer as String: 3]
    let video: [String: Any] = ["window_number": 4, "document": false, "widget": "AraratVideoOverlayWindow", "opener": "video-tab"]
    func matches(_ probe: [String: Any], document: Bool = false, pid: Int32 = 123,
                 windows: [[String: Any]]? = nil, screen: CGRect = CGRect(x: 0, y: 0, width: 800, height: 600)) -> Bool {
        PictureInPictureCheck.window(probe: probe, opener: "video-tab", document: document,
                                     windows: windows ?? [row], pid: pid, screen: screen) != nil
    }
    #expect(matches(video))
    #expect(!matches(video.merging(["widget": "PictureInPictureWindow"]) { _, new in new }))
    #expect(!matches(video, pid: 124))
    #expect(!matches(video.merging(["opener": "another-tab"]) { _, new in new }))
    #expect(!matches(video.merging(["window_number": 5]) { _, new in new }))
    #expect(!matches(video, windows: [row.merging([kCGWindowLayer as String: 0]) { _, new in new }]))
    #expect(!matches(video, windows: [row, row.merging([kCGWindowNumber as String: 9]) { _, new in new }]))
    #expect(matches(video, windows: [row, row.merging([kCGWindowOwnerPID as String: Int32(321)]) { _, new in new }]))
    #expect(!matches(video, screen: CGRect(x: 0, y: 0, width: 439, height: 600)))
    let child = video.merging(["document": true, "frame": "DocumentPipFrameView"]) { _, new in new }
    #expect(matches(child, document: true))
    #expect(!matches(child.merging(["frame": "BrowserFrameView"]) { _, new in new }, document: true))
}

@Test func pictureInPicturePixelsRejectUniformVideoAndDetectFrameChanges() throws {
    let context = try #require(CGContext(data: nil, width: 8, height: 8, bitsPerComponent: 8, bytesPerRow: 32,
                                        space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    context.setFillColor(gray: 0, alpha: 1)
    context.fill(CGRect(x: 0, y: 0, width: 8, height: 8))
    context.setFillColor(gray: 1, alpha: 1)
    context.fill(CGRect(x: 0, y: 0, width: 1, height: 8))
    let window = try #require(context.makeImage())
    let black = try #require(PictureInPictureCheck.pixels(window, video: true))
    let full = try #require(PictureInPictureCheck.pixels(window, video: false))
    #expect(Set(black).count == 1)
    #expect(Set(full).count == 2)

    context.fill(CGRect(x: 2, y: 2, width: 2, height: 4))
    let firstFrame = try #require(context.makeImage())
    let first = try #require(PictureInPictureCheck.pixels(firstFrame, video: true))
    context.fill(CGRect(x: 4, y: 2, width: 1, height: 4))
    let secondFrame = try #require(context.makeImage())
    let second = try #require(PictureInPictureCheck.pixels(secondFrame, video: true))
    #expect(Set(first).count == 2)
    #expect(PictureInPictureCheck.differentPixels(first, first) == 0)
    #expect(PictureInPictureCheck.differentPixels(first, second) == 4)
}

@Test func pictureInPictureFailureReportsReachedPhaseAndWait() throws {
    PictureInPictureCheck.progress.record(phase: 3, attempts: 97, step: "waiting for video-playing")
    let failure = PictureInPictureCheck.progress.failure()
    #expect(failure["phase"] as? Int == 3)
    #expect(failure["attempts"] as? Int == 97)
    #expect(failure["error"] as? String == "waiting for video-playing")
    #expect(JSONSerialization.isValidJSONObject(failure))
}

@Test @MainActor
func pictureInPictureFindsTheNavigatedSeedWhileAnotherTabIsActive() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let runtime = Runtime(windowID: "pip-seed")
    let session = WorkspaceSession()
    _ = try EngineAdapter(path: directory.appendingPathComponent("workspace.sqlite").path, windowID: runtime.windowID,
                          card: NSView(), seedSingleCheck: true, session: session)
    let window = runtime.windowID
    let url = "file:///tmp/pip-fixture/index.html?variant=video-only"
    let (seed, snapshot) = try session.queue.sync {
        let store = try #require(session.store)
        let initial = store.snapshot(windowId: window)
        let seed = try #require(Runtime.dialogSeedRows(initial).first)
        _ = try store.setTabUrl(windowId: window, id: seed.id, url: url)
        return (seed, try store.createTab(windowId: window, url: url + "#pip-away"))
    }
    runtime.browserCheckSeedID = seed.id
    runtime.snapshot = snapshot
    runtime.sliceRows = Runtime.dialogSeedRows(snapshot).filter { $0.url == seed.url }
    #expect(runtime.sliceRows.isEmpty)
    #expect(snapshot.selectedId != seed.id)
    #expect(runtime.pipSeedRow?.id == seed.id)
    #expect(runtime.pipSeedRow?.url == url)
}

@Test func pictureInPictureRequiresTheDrawnPlaybackButtonBeforeClicking() {
    let center = CGPoint(x: 311, y: 175)
    let playback: [String: Any] = ["x": 281, "y": 145, "width": 60, "height": 60, "enabled": true]
    let side = playback.merging(["x": 200]) { _, new in new }
    let disabled = playback.merging(["enabled": false]) { _, new in new }
    #expect(!PictureInPictureCheck.hasEnabledControl(at: center, probe: ["controls": []]))
    #expect(!PictureInPictureCheck.hasEnabledControl(at: center, probe: ["controls": [side, disabled]]))
    #expect(PictureInPictureCheck.hasEnabledControl(at: center, probe: ["controls": [side, playback]]))
}

@Test func pictureInPictureRevealsHiddenControlsWhileWaitingForCaptionClose() {
    let disabled: [String: Any] = ["name": "Next track", "enabled": false]
    let enabled: [String: Any] = ["name": "Next track", "enabled": true]
    guard case .revealControls = PictureInPictureCheck.captionTransition(controls: [], opening: false),
          case .wait = PictureInPictureCheck.captionTransition(controls: [disabled], opening: false),
          case .confirmed(let closed) = PictureInPictureCheck.captionTransition(controls: [enabled], opening: false),
          case .confirmed(let opened) = PictureInPictureCheck.captionTransition(controls: [disabled], opening: true) else {
        Issue.record("Hidden controls must be revealed before checking the caption transition")
        return
    }
    #expect(closed["enabled"] as? Bool == true)
    #expect(opened["enabled"] as? Bool == false)
}

@Test func pictureInPictureClosesTheCaptionDialogWithTheOriginalButton() throws {
    let button: [String: Any] = ["name": "Live Caption", "x": 1861, "y": 562, "width": 28, "height": 28]
    let toggle = button.merging(["x": 1842, "y": 444]) { _, new in new }
    let bounds = PictureInPictureCheck.rect(button)
    let selected = try #require(PictureInPictureCheck.control(named: "Live Caption", in: [toggle, button], matching: bounds))
    #expect(PictureInPictureCheck.rect(selected) == bounds)
    #expect(PictureInPictureCheck.control(named: "Live Caption", in: [toggle], matching: bounds) == nil)
}

@Test @MainActor
func pictureInPictureReusesTheExistingAwayTabAfterReturningToTheOpener() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let runtime = Runtime(windowID: "pip-away")
    let session = WorkspaceSession()
    let window = runtime.windowID
    _ = try EngineAdapter(path: directory.appendingPathComponent("workspace.sqlite").path, windowID: window,
                          card: NSView(), seedSingleCheck: true, session: session)
    let url = "file:///tmp/pip-fixture/index.html?variant=video-only"
    let (opener, away, snapshot) = try session.queue.sync {
        let store = try #require(session.store)
        let opener = try #require(store.createTab(windowId: window, url: url).selectedId)
        let away = try #require(store.createTab(windowId: window, url: url + "#pip-away").selectedId)
        _ = try store.createTab(windowId: window, url: url + "#other")
        return (opener, away, try store.selectItem(windowId: window, id: opener))
    }
    runtime.snapshot = snapshot
    #expect(snapshot.selectedId == opener)
    let row = try #require(runtime.pipAwayRow(url))
    #expect(row.id == away)
    #expect(runtime.pipAwayRow(url + "&wrong") == nil)
    let selected = try session.queue.sync { try #require(session.store).selectItem(windowId: window, id: row.id) }
    #expect(selected.selectedId == away)
    #expect(Set(selected.spaces.flatMap(\.today).map(\.id)) == Set(snapshot.spaces.flatMap(\.today).map(\.id)))
}

@Test @MainActor
func pictureInPictureCapturesTheOverlayWhenTheOpenerHasNoWindow() throws {
    _ = NSApplication.shared
    let screen = try #require(NSScreen.screens.first)
    let frame = CGRect(x: screen.frame.midX, y: screen.frame.midY, width: 150, height: 100)
    let overlay = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false, screen: screen)
    overlay.isReleasedWhenClosed = false
    defer { overlay.close() }
    let opener = NSView()
    #expect(opener.window == nil)
    let probe: [String: Any] = ["window_number": overlay.windowNumber]
    let target = try #require(PictureInPictureCheck.captureTarget(probe: probe, windows: [overlay]))
    #expect(target.window === overlay)
    #expect(target.screenBounds == CGRect(origin: .zero, size: screen.frame.size))
    #expect(PictureInPictureCheck.captureTarget(probe: probe, windows: []) == nil)
}
