import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

extension Runtime {
    nonisolated static let mediaProgress = ScreenCheckProgress("waiting for first media player tick")

    func mediaStep(_ step: String) {
        Self.mediaProgress.record(phase: browserCheckPhase, attempts: browserCheckAttempts, step: step)
    }

    func mediaFixtureRow(_ item: String) -> Row? {
        snapshot.spaces.first { $0.id == snapshot.shownSpaceId }?.today.first { $0.id == item }
    }

    func mediaSelectionSettled(_ item: String, active: String?) -> Bool {
        active == item && snapshot.selectedId == item && keyboardSelectionSettled(item)
    }

    func mediaScreenTick(_ host: (any ARWindowHostAPI)?) {
        guard browserCheckPhase == 0 else { return }
        guard let host else { mediaStep("waiting for window host"); return }
        guard let sidebar else { mediaStep("waiting for sidebar"); return }
        guard let adapter else { mediaStep("waiting for engine adapter"); return }
        guard let workspace else { mediaStep("waiting for workspace adapter"); return }
        guard let space = snapshot.spaces.first(where: { $0.id == snapshot.shownSpaceId }) else {
            mediaStep("waiting for shown space (shown=\(snapshot.shownSpaceId ?? "nil"), spaces=\(snapshot.spaces.count))")
            return
        }
        guard let away = space.today.first(where: { $0.url != nil }) else { mediaStep("waiting for Today seed in \(space.id)"); return }
        guard host.hasBrowser() else { mediaStep("waiting for browser host to attach"); return }
        let window = host.window()
        func keyWindowReady() -> Bool {
            CheckWindowWait.keyWindowReady(NSApp.isActive && window.isVisible && window.isKeyWindow) {
                NSApp.activate(ignoringOtherApps: true)
                window.makeKeyAndOrderFront(nil)
            }
        }
        mediaStep("waiting for key window")
        guard keyWindowReady() else {
            mediaStep("waiting for key window \(window.windowNumber), app key \(NSApp.keyWindow?.windowNumber.description ?? "none")")
            return
        }
        browserCheckPhase = 1
        mediaStep("waiting for media fixture task")
        Task { @MainActor in
            var passed: [String] = []
            var images: [String: String] = [:]
            let card = sidebar.mediaCard
            @MainActor func failure(_ message: String) -> NSError {
                NSError(domain: "Ararat.MediaPlayerCheck", code: 1, userInfo: [NSLocalizedDescriptionKey: message])
            }
            @MainActor func expect(_ name: String, _ condition: () -> Bool) async throws {
                mediaStep(name)
                let deadline = ContinuousClock.now + .seconds(8)
                while !condition() {
                    guard ContinuousClock.now < deadline else { throw failure(name) }
                    try await Task.sleep(for: .milliseconds(50))
                }
                passed.append(name)
            }
            @MainActor func capture(_ name: String) throws {
                guard let path = promptScreenScreenshot(window, name: "media-" + name) else { throw failure("capture " + name) }
                images[name] = path
            }
            @MainActor func click(_ view: NSView, _ local: NSPoint) throws {
                guard view.window === window, window.isKeyWindow, !view.isHiddenOrHasHiddenAncestor,
                      let top = NSScreen.screens.first?.frame.maxY, CheckWindowWait.canPostHID() else { throw failure("HID target") }
                let point = window.convertPoint(toScreen: view.convert(local, to: nil))
                guard NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0) == window.windowNumber else { throw failure("HID window") }
                for type in [CGEventType.leftMouseDown, .leftMouseUp] {
                    guard let event = WindowDragCheckState.mouseEvent(type, at: CGPoint(x: point.x, y: top - point.y)) else { throw failure("HID event") }
                    CheckWindowWait.postHID(event)
                }
            }
            @MainActor func button(_ name: String) throws -> NSButton {
                @MainActor func find(_ view: NSView) -> NSButton? {
                    if let button = view as? NSButton, button.accessibilityLabel() == name { return button }
                    return view.subviews.lazy.compactMap(find).first
                }
                guard let view = find(card) else { throw failure("missing AX button " + name) }
                return view
            }
            @MainActor func press(_ name: String) throws {
                let control = try button(name)
                guard control.isEnabled else { throw failure("disabled " + name) }
                try click(control, NSPoint(x: control.bounds.midX, y: control.bounds.midY))
            }
            @MainActor func key(_ code: CGKeyCode) throws {
                guard window.isKeyWindow, CheckWindowWait.canPostHID(),
                      let events = SettingsATCInput.events(code: code) else { throw failure("keyboard HID event") }
                for event in events { CheckWindowWait.postHID(event) }
            }
            @MainActor func pageState(_ tab: any ARTabAPI) -> [String: Any] {
                (try? JSONSerialization.jsonObject(with: Data(tab.title.utf8))) as? [String: Any] ?? [:]
            }
            @MainActor func pageClick(_ tab: any ARTabAPI, y: CGFloat) throws {
                guard let view = tab.view else { throw failure("missing fixture view") }
                try click(view, NSPoint(x: 44, y: view.isFlipped ? y : view.bounds.height - y))
            }
            @MainActor func session(_ tab: any ARTabAPI) -> TabMediaSession? {
                adapter.mediaSessions.first { $0.live == tab.liveId }
            }
            @MainActor func selectRow(_ row: Row, _ step: String) async throws {
                keyboardSelectionMark = keyboardCommandTx
                selectCheckSeed(row)
                try await expect(step) { mediaSelectionSettled(row.id, active: host.activeItemId()) }
            }
            @MainActor func select(_ tab: any ARTabAPI) async throws {
                guard let item = tab.itemId, let row = mediaFixtureRow(item) else { throw failure("missing fixture row") }
                try await selectRow(row, "selected " + tab.url)
                try await expect("key window for " + tab.url) { keyWindowReady() }
            }
            @MainActor func checkMute(_ tab: any ARTabAPI, playing: Bool) async throws {
                guard let original = session(tab) else { throw failure("missing session before mute") }
                func unchanged(_ state: TabMediaSession?) -> Bool {
                    state?.generation == original.generation && state?.order == original.order && state?.playing == playing
                }
                try press("Mute tab")
                try await expect("mute preserves identity and playback \(playing)") {
                    unchanged(card.source) && card.source?.muted == true && card.source?.controllable == false &&
                        tab.itemId.flatMap { adapter.rowStates[$0]?.muted } == true
                }
                guard !adapter.performMediaAction(.mute, session: original),
                      try !button(playing ? "Pause" : "Play").isEnabled else { throw failure("mute accepted stale action") }
                try press("Unmute tab")
                try await expect("unmute restores controls \(playing)") {
                    unchanged(card.source) && card.source?.muted == false && card.source?.controllable == true &&
                        pageState(tab)["paused"] as? Bool == !playing && tab.itemId.flatMap { adapter.rowStates[$0]?.muted } == false
                }
                guard !adapter.performMediaAction(.unmute, session: original) else { throw failure("duplicate unmute") }
            }
            @MainActor func start(_ base: URL, _ variant: String) async throws -> any ARTabAPI {
                let url = base.absoluteString + "?screen&" + variant
                mediaStep("requesting fixture tab: \(url)")
                adapter.openCommandURL(url, expectedSpace: snapshot.shownSpaceId, profile: host.profileDirectory())
                @MainActor func tab() -> (any ARTabAPI)? {
                    guard let active = host.activeItemId(), snapshot.selectedId == active else { return nil }
                    return (host.tabs() as? [any ARTabAPI])?.first { $0.url == url && $0.itemId == active }
                }
                try await expect("active fixture tab: \(url)") { tab() != nil }
                try await expect("open " + variant) {
                    guard let source = tab(), !source.isLoading, source.navigationCount > 0,
                          !pageState(source).isEmpty, source.view?.window === window else { return false }
                    return keyWindowReady()
                }
                guard let source = tab() else { throw failure("missing fixture") }
                try pageClick(source, y: 28)
                try await expect("playing " + variant) { pageState(source)["paused"] as? Bool == false && (pageState(source)["time"] as? Int ?? 0) > 0 }
                return source
            }
            do {
                mediaStep("validating --ararat-media-fixture")
                guard let argument = CommandLine.arguments.first(where: { $0.hasPrefix("--ararat-media-fixture=") }) else {
                    throw failure("missing --ararat-media-fixture")
                }
                let file = URL(fileURLWithPath: String(argument.dropFirst("--ararat-media-fixture=".count)))
                guard FileManager.default.isReadableFile(atPath: file.path) else { throw failure("unreadable fixture: \(file.path)") }
                mediaStep("selecting seed tab")
                selectCheckSeed(away)
                try await expect("seed selected") {
                    mediaStep("waiting for active seed tab: \(checkSeedSelectionStage)")
                    guard host.activeItemId() == away.id, snapshot.selectedId == away.id,
                          let seed = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == away.id }) else { return false }
                    return !seed.isLoading && seed.navigationCount > 0
                }
                let dock = sidebar.dockCheckView
                @MainActor func dotsFrame() -> NSRect { dock.convert(dock.bounds, to: nil) }
                let baseline = dotsFrame()
                let videoOnly = try await start(file, "video-only")
                try await selectRow(away, "selected seed after video-only playback")
                mediaStep("video-only playback has no card")
                let noCardDeadline = ContinuousClock.now + .seconds(2)
                repeat {
                    guard host.activeItemId() == away.id else { throw failure("video-only check lost seed selection") }
                    guard card.isHidden else { throw failure("video-only playback showed a card") }
                    guard session(videoOnly) == nil else { throw failure("video-only tab became a media candidate") }
                    try await Task.sleep(for: .milliseconds(50))
                } while ContinuousClock.now < noCardDeadline
                passed.append("video-only playback has no card")
                if ProcessInfo.processInfo.environment["ARARAT_MEDIA_VARIANT"] == "video-only" {
                    try await select(videoOnly)
                    try pageClick(videoOnly, y: 286)
                    try await expect("site button opens video-only PiP") {
                        host.checkPictureInPictureWindow()["opener"] as? String == videoOnly.liveId && pageState(videoOnly)["entries"] as? Int == 1
                    }
                    guard let number = host.checkPictureInPictureWindow()["window_number"] as? Int else { throw failure("missing video-only window") }
                    try await selectRow(away, "selected seed")
                    try await expect("manual video-only PiP persists away") { host.activeItemId() == away.id && host.checkPictureInPictureWindow()["window_number"] as? Int == number }
                    try await select(videoOnly)
                    try await expect("return preserves manual video-only PiP") {
                        host.checkPictureInPictureWindow()["window_number"] as? Int == number && pageState(videoOnly)["exits"] as? Int == 0
                    }
                    try pageClick(videoOnly, y: 286)
                    try await expect("site button closes video-only PiP") { host.checkPictureInPictureWindow().isEmpty && pageState(videoOnly)["exits"] as? Int == 1 }
                    try await selectRow(away, "selected seed")
                    try await expect("no video-only card after closing PiP") { host.activeItemId() == away.id && card.isHidden }
                    try capture("video-only")
                    finishBrowserCheck(ok: true, values: ["variant": "video-only", "conditions": passed, "screenshots": images])
                    return
                }
                let unsupported = try await start(file, "unsupported")
                try await selectRow(away, "selected seed")
                try await expect("unsupported video card") { card.source?.live == unsupported.liveId }
                let popOut = try button("Picture in Picture")
                guard !popOut.isEnabled, let unsupportedSession = session(unsupported),
                      !adapter.performMediaAction(.enterPiP, session: unsupportedSession) else { throw failure("unsupported PiP") }
                let competitor = try await start(file, "av&other")
                try await selectRow(away, "selected seed")
                try await expect("other opener available") { card.source?.live == competitor.liveId && popOut.isEnabled }
                guard let other = session(competitor) else { throw failure("missing other opener") }
                let video = try await start(file, "av")
                try await selectRow(away, "selected seed")
                try await expect("video card can enter PiP") { card.source?.live == video.liveId && popOut.isEnabled }
                guard let opener = session(video) else { throw failure("missing opener") }
                try press("Picture in Picture")
                try await expect("manual PiP keeps card and opens the video widget once") {
                    let probe = host.checkPictureInPictureWindow()
                    return card.source?.live == video.liveId && !card.isHidden && !popOut.isEnabled &&
                        probe["opener"] as? String == video.liveId && probe["document"] as? Bool == false &&
                        probe["widget"] as? String == "AraratVideoOverlayWindow" && pageState(video)["entries"] as? Int == 1
                }
                guard let number = host.checkPictureInPictureWindow()["window_number"] as? Int,
                      let overlay = NSApp.windows.first(where: { $0.windowNumber == number }),
                      let image = promptScreenScreenshot(overlay, name: "media-video-pip", withoutShadow: true),
                      !adapter.performMediaAction(.enterPiP, session: opener),
                      !adapter.performMediaAction(.enterPiP, session: other) else { throw failure("duplicate or replacement PiP") }
                images["video-pip"] = image
                guard !card.isHidden, card.source?.live == video.liveId, overlay.screen == window.screen,
                      let pair = promptScreenScreenshot(window, name: "media-card-and-pip", overlay: overlay) else { throw failure("card and PiP capture") }
                images["card-and-pip"] = pair
                func frame(_ path: String) -> (width: Int, height: Int, pixels: [UInt32])? {
                    guard let data = try? Data(contentsOf: URL(fileURLWithPath: path)),
                          let bitmap = NSBitmapImageRep(data: data)?.cgImage,
                          let pixels = PictureInPictureCheck.pixels(bitmap, video: true), let first = pixels.first,
                          pixels.contains(where: { $0 != first }) else { return nil }
                    return (bitmap.width, bitmap.height, pixels)
                }
                var baselineFrame = frame(image)
                let deadline = ContinuousClock.now + .seconds(8)
                while images["video-pip-second"] == nil {
                    try await Task.sleep(for: .milliseconds(550))
                    guard ContinuousClock.now < deadline else { throw failure("static PiP video") }
                    guard host.checkPictureInPictureWindow()["window_number"] as? Int == number,
                          let path = promptScreenScreenshot(overlay, name: "media-video-pip-sample", withoutShadow: true),
                          let sample = frame(path) else { continue }
                    if let first = baselineFrame {
                        if first.width == sample.width && first.height == sample.height &&
                            PictureInPictureCheck.differentPixels(first.pixels, sample.pixels) > 0 {
                            images["video-pip-second"] = path
                        }
                    } else {
                        baselineFrame = sample
                        images["video-pip"] = path
                    }
                }
                let firstTime = pageState(video)["time"] as? Int ?? -1
                try await expect("same PiP window advances") {
                    (pageState(video)["time"] as? Int ?? -1) > firstTime && pageState(video)["entries"] as? Int == 1 &&
                        pageState(competitor)["entries"] as? Int == 0 && host.checkStockBrowsers() == 0 &&
                        host.checkPictureInPictureWindow()["window_number"] as? Int == number
                }
                try await select(video)
                try await expect("return to opener preserves manual card PiP") {
                    host.checkPictureInPictureWindow()["window_number"] as? Int == number && pageState(video)["exits"] as? Int == 0
                }
                try await selectRow(away, "selected seed")
                try await expect("background opener card restored") { host.activeItemId() == away.id && card.source?.live == video.liveId && keyWindowReady() }
                try press("Next track")
                try await expect("closing PiP enables the same card") {
                    pageState(video)["exits"] as? Int == 1 && host.checkPictureInPictureWindow().isEmpty &&
                        card.source?.live == video.liveId && popOut.isEnabled && session(competitor)?.canEnterPiP == true
                }
                for tab in [video, competitor, unsupported] {
                    guard let item = tab.itemId else { throw failure("missing video item") }
                    adapter.close(id: item, archive: false, expectedLive: tab.liveId)
                    try await expect("closed video fixture") { session(tab) == nil }
                }
                EngineSiteSettingsHost.apply(.board.replacing(.autoPictureInPicture, with: .block))
                let handler = try await start(file, "av&document-handler")
                try await select(videoOnly)
                try await expect("site handler card ready") { card.source?.live == handler.liveId && popOut.isEnabled }
                guard let handlerSession = session(handler) else { throw failure("missing handler session") }
                try press("Picture in Picture")
                do {
                    try await expect("site handler pending once") {
                        pageState(handler)["handlers"] as? Int == 1 && !popOut.isEnabled &&
                            host.checkPictureInPictureWindow().isEmpty
                    }
                } catch {
                    throw failure("site handler pending once: page=\(pageState(handler)) " +
                                  "pop_out=\(popOut.isEnabled) pip=\(host.checkPictureInPictureWindow())")
                }
                guard !adapter.performMediaAction(.enterPiP, session: handlerSession) else { throw failure("duplicate pending card request") }
                try pageClick(videoOnly, y: 286)
                try await expect("site button refused while card request pending") {
                    pageState(videoOnly)["denied"] as? Int == 1 && pageState(videoOnly)["entries"] as? Int == 0 && host.checkPictureInPictureWindow().isEmpty
                }
                try await select(handler)
                try pageClick(handler, y: 350)
                try await expect("site handler opens standalone Document PiP once") {
                    let probe = host.checkPictureInPictureWindow()
                    return probe["opener"] as? String == handler.liveId && probe["document"] as? Bool == true &&
                        probe["frame"] as? String == "DocumentPipFrameView" && host.checkStockBrowsers() == 0 &&
                        pageState(handler)["documents"] as? Int == 1 && pageState(handler)["entries"] as? Int == 0
                }
                try await select(videoOnly)
                try pageClick(videoOnly, y: 286)
                try await expect("site button replaces completed card PiP") {
                    let probe = host.checkPictureInPictureWindow()
                    return probe["opener"] as? String == videoOnly.liveId && probe["document"] as? Bool == false &&
                        pageState(videoOnly)["entries"] as? Int == 1 && pageState(handler)["documentExits"] as? Int == 1 &&
                        pageState(handler)["handlers"] as? Int == 1
                }
                try pageClick(videoOnly, y: 286)
                try await expect("replacement window closed") { host.checkPictureInPictureWindow().isEmpty && pageState(videoOnly)["exits"] as? Int == 1 }
                guard let handlerItem = handler.itemId else { throw failure("missing handler item") }
                adapter.close(id: handlerItem, archive: false, expectedLive: handler.liveId)
                try await expect("closed handler fixture") { session(handler) == nil }
                EngineSiteSettingsHost.apply(.board)
                for variant in ["silent", "muted"] {
                    let excluded = try await start(file, variant)
                    guard session(excluded) == nil else { throw failure(variant + " playback became a media candidate") }
                    try await selectRow(away, "selected seed")
                    guard let time = pageState(excluded)["time"] as? Int else { throw failure("missing playback time") }
                    let pausesInBackground = variant == "muted"
                    try await expect(variant + " playback excluded in background") {
                        let page = pageState(excluded)
                        return host.activeItemId() == away.id && card.isHidden && session(excluded) == nil &&
                            page["paused"] as? Bool == pausesInBackground &&
                            (pausesInBackground || (page["time"] as? Int ?? 0) > time)
                    }
                }
                let first = try await start(file, "tracks")
                try await expect("visible source excluded") { card.isHidden && adapter.mediaSessions.contains { $0.live == first.liveId && $0.visible } }
                try await selectRow(away, "selected seed")
                try await expect("background source") { card.source?.live == first.liveId && !card.isHidden && dotsFrame() == baseline }
                try capture("playing")
                guard try !button("Picture in Picture").isEnabled else { throw failure("PiP enabled") }
                let pause = try button("Pause")
                guard pause.canBecomeKeyView else {
                    throw failure("Pause cannot take keyboard focus; run defaults write -g AppleKeyboardUIMode -int 2 before launch")
                }
                guard let preceding = pause.previousValidKeyView, preceding !== pause,
                      window.makeFirstResponder(preceding), window.firstResponder === preceding else {
                    throw failure("cannot focus preceding control; check guest Keyboard navigation")
                }
                try key(48)
                do {
                    try await expect("Tab focuses Pause") { window.firstResponder === pause }
                } catch {
                    @MainActor func name(_ responder: NSResponder?) -> String {
                        guard let responder else { return "nil" }
                        let label = (responder as? NSView)?.accessibilityLabel() ?? ""
                        return String(describing: type(of: responder)) + (label.isEmpty ? "" : " " + label)
                    }
                    throw failure("Tab focuses Pause: preceding=\(name(preceding)) " +
                                  "next=\(name(preceding.nextValidKeyView)) responder=\(name(window.firstResponder)) " +
                                  "key=\(window.isKeyWindow)")
                }
                try key(49)
                try await expect("Space pauses playback and retains card") { card.source?.playing == false && pageState(first)["paused"] as? Bool == true }
                try await checkMute(first, playing: false)
                try press("Next track")
                try await expect("next handler once") { pageState(first)["next"] as? Int == 1 }
                try press("Previous track")
                try await expect("previous handler once") { pageState(first)["previous"] as? Int == 1 }
                try press("Play")
                try await expect("resumed") { card.source?.playing == true && pageState(first)["paused"] as? Bool == false }
                try await checkMute(first, playing: true)
                let second = try await start(file, "noTracks")
                try await selectRow(away, "selected seed")
                try await expect("newer source selected") { card.source?.live == second.liveId }
                guard let older = session(first), let newer = session(second),
                      adapter.performMediaAction(.next, session: older),
                      !adapter.performMediaAction(.next, session: newer) else { throw failure("same-title routing") }
                try await expect("only older same-title tab received next") {
                    pageState(first)["next"] as? Int == 2 && pageState(second)["next"] as? Int == 0
                }
                guard try !button("Next track").isEnabled, try !button("Previous track").isEnabled else { throw failure("unsupported tracks") }
                try press("Hide media player")
                try await expect("dismissed source replaced") { card.source?.live == first.liveId }
                let hiddenTime = pageState(second)["time"] as? Int
                try await expect("dismissed playback advances") { hiddenTime != nil && (pageState(second)["time"] as? Int) != hiddenTime && card.source?.live == first.liveId }
                try press("Show source tab, Shared track")
                try await expect("returned to exact source") { host.activeItemId() == first.itemId && card.isHidden && dotsFrame() == baseline }
                try capture("returned")
                guard let item = first.itemId else { throw failure("unmapped media tab") }
                mediaStep("creating split")
                let split = await withCheckedContinuation { reply in
                    adapter.makeSplit(dragged: away.id, target: item, side: .right) { reply.resume(returning: $0 != nil) }
                }
                guard split else { throw failure("create split") }
                try await expect("visible sibling excluded") {
                    host.activeItemId() == away.id && adapter.mediaSessions.contains { $0.live == first.liveId && $0.visible } && card.isHidden
                }
                mediaStep("creating media check space")
                let created: WorkspaceSnapshot = try await withCheckedThrowingContinuation { reply in
                    workspace.createSpace(name: "Media check") { reply.resume(with: $0) }
                }
                show(created)
                try await expect("other space candidate") { snapshot.shownSpaceId != space.id && card.source?.live == first.liveId }
                try press("Show source tab, Shared track")
                try await expect("source space and pane restored") {
                    snapshot.shownSpaceId == space.id && host.activeItemId() == item && adapter.checkSplitMembers(item).contains(away.id) && card.isHidden
                }
                try capture("source-split")
                guard let beforeReload = session(first) else { throw failure("missing source before reload") }
                try pageClick(first, y: 155)
                try await expect("same document keeps generation") {
                    first.url.hasSuffix("#same-document") && session(first)?.generation == beforeReload.generation
                }
                let oldInstance = pageState(first)["instance"] as? String
                try pageClick(first, y: 92)
                try await expect("old metadata dropped after document replacement") {
                    guard let instance = pageState(first)["instance"] as? String else { return false }
                    return instance != oldInstance && session(first) == nil
                }
                try pageClick(first, y: 28)
                try await expect("new document has its own session") {
                    session(first).map { $0.generation != beforeReload.generation && $0.title == "Shared track" } == true
                }
                guard let replacement = session(first),
                      !adapter.performMediaAction(.pause, session: beforeReload),
                      pageState(first)["paused"] as? Bool == false,
                      adapter.performMediaAction(.mute, session: replacement) else { throw failure("stale document command") }
                try await expect("muted before end") { session(first)?.muted == true && session(first)?.controllable == false }
                try pageClick(first, y: 220)
                try await expect("end while muted invalidates") { pageState(first)["paused"] as? Bool == true && session(first) == nil }
                guard !adapter.performMediaAction(.unmute, session: replacement) else { throw failure("ended session accepted command") }
                host.setTabMuted(false, itemId: item)
                try pageClick(first, y: 28)
                try await expect("playing before crash") { session(first)?.playing == true }
                guard let beforeCrash = session(first), first.checkCrashRenderer() else { throw failure("crash renderer") }
                try await expect("crashed source removed") { first.crashed && session(first) == nil }
                guard !adapter.performMediaAction(.play, session: beforeCrash) else { throw failure("crashed source accepted command") }
                let closing = try await start(file, "close")
                try await expect("metadata changing before close") { session(closing)?.title.hasPrefix("Closing ") == true }
                guard let closeItem = closing.itemId, let beforeClose = session(closing) else { throw failure("missing source before close") }
                adapter.close(id: closeItem, archive: false, expectedLive: beforeClose.live)
                try await expect("closed source removed") {
                    !(host.tabs() as? [any ARTabAPI] ?? []).contains { $0.liveId == beforeClose.live } &&
                        !adapter.mediaSessions.contains { $0.live == beforeClose.live }
                }
                try await Task.sleep(for: .milliseconds(250))
                guard !adapter.mediaSessions.contains(where: { $0.live == beforeClose.live || $0.title.hasPrefix("Closing ") }),
                      !adapter.performMediaAction(.pause, session: beforeClose) else { throw failure("closed source accepted command") }
                finishBrowserCheck(ok: true, values: ["variant": "av", "conditions": passed, "screenshots": images])
            } catch {
                finishBrowserCheck(ok: false, values: ["conditions": passed, "screenshots": images,
                                                       "error": error.localizedDescription])
            }
        }
    }
}
