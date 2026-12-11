import AppKit
import AraratEngineAPI
import AraratKit

enum PictureInPictureCheck {
    static let progress = ScreenCheckProgress("waiting for first PiP tick")

    static func window(probe: [String: Any], opener: String, document: Bool,
                       windows: [[String: Any]], pid: Int32, screen: CGRect) -> [String: Any]? {
        let floating = windows.filter {
            $0[kCGWindowOwnerPID as String] as? Int32 == pid && $0[kCGWindowLayer as String] as? Int == 3
        }
        guard probe["opener"] as? String == opener, probe["document"] as? Bool == document,
              let number = probe["window_number"] as? Int, number > 0,
              document ? probe["frame"] as? String == "DocumentPipFrameView"
                       : probe["widget"] as? String == "AraratVideoOverlayWindow",
              floating.count == 1, let row = floating.first, row[kCGWindowNumber as String] as? Int == number,
              let bounds = row[kCGWindowBounds as String] as? NSDictionary,
              let rect = CGRect(dictionaryRepresentation: bounds), !rect.isEmpty, screen.contains(rect) else { return nil }
        return probe.merging(["bounds": bounds, "level": 3, "pid": pid]) { _, new in new }
    }

    @MainActor
    static func captureTarget(probe: [String: Any], windows: [NSWindow]) -> (window: NSWindow, screenBounds: CGRect)? {
        guard let number = probe["window_number"] as? Int, number > 0,
              let window = windows.first(where: { $0.windowNumber == number }),
              let screen = window.screen?.frame, let top = NSScreen.screens.first?.frame.maxY else { return nil }
        return (window, CGRect(x: screen.minX, y: top - screen.maxY, width: screen.width, height: screen.height))
    }

    static func pixels(_ image: CGImage, video: Bool) -> [UInt32]? {
        let width = image.width, height = image.height
        let region = CGRect(x: width / 4, y: height / 4, width: max(1, width / 2), height: max(1, height / 2))
        guard let source = video ? image.cropping(to: region) : image else { return nil }
        var pixels = [UInt32](repeating: 0, count: source.width * source.height)
        let drawn = pixels.withUnsafeMutableBytes { buffer -> Bool in
            guard let context = CGContext(data: buffer.baseAddress, width: source.width, height: source.height,
                bitsPerComponent: 8, bytesPerRow: source.width * 4, space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return false }
            context.draw(source, in: CGRect(x: 0, y: 0, width: source.width, height: source.height))
            return true
        }
        return drawn ? pixels.map { $0 & 0x00ff_ffff } : nil
    }

    static func rect(_ control: [String: Any]) -> CGRect {
        CGRect(x: control["x"] as? Int ?? 0, y: control["y"] as? Int ?? 0,
               width: control["width"] as? Int ?? 0, height: control["height"] as? Int ?? 0)
    }

    static func hasEnabledControl(at point: CGPoint, probe: [String: Any]) -> Bool {
        let controls = probe["controls"] as? [[String: Any]] ?? []
        return controls.contains { $0["enabled"] as? Bool == true && rect($0).contains(point) }
    }

    static func control(named name: String, in controls: [[String: Any]], matching bounds: CGRect? = nil) -> [String: Any]? {
        controls.first { $0["name"] as? String == name && (bounds == nil || rect($0) == bounds) }
    }

    enum CaptionTransition {
        case revealControls
        case wait
        case confirmed([String: Any])
    }

    static func captionTransition(controls: [[String: Any]], opening: Bool) -> CaptionTransition {
        guard let next = controls.first(where: { $0["name"] as? String == "Next track" }) else { return .revealControls }
        return next["enabled"] as? Bool == !opening ? .confirmed(next) : .wait
    }

    static func trace(_ detail: String) {
        let uptime = ProcessInfo.processInfo.systemUptime
        FileHandle.standardError.write(Data("ararat-trace: pip overlay uptime=\(uptime) \(detail)\n".utf8))
    }

    static func differentPixels(_ first: [UInt32], _ second: [UInt32]) -> Int {
        zip(first, second).lazy.filter { $0.0 != $0.1 }.count
    }

    static func matchesAwayPlayback(_ sample: [String: Any], expectsPiP: Bool) -> Bool {
        guard sample["in_pip"] as? Bool == expectsPiP,
              sample["entries"] as? Int == (expectsPiP ? 1 : 0),
              sample["exits"] as? Int == 0 else { return false }
        return expectsPiP ? sample["paused"] as? Bool == false : sample["visibility"] as? String == "hidden"
    }
}

extension Runtime {
    private var pipFixtureRows: [Row] {
        snapshot.spaces.first { $0.id == snapshot.shownSpaceId }?.today ?? []
    }

    var pipSeedRow: Row? {
        pipFixtureRows.first { $0.id == browserCheckSeedID }
    }

    func pipAwayRow(_ fixtureURL: String) -> Row? {
        pipFixtureRows.first { $0.url == fixtureURL + "#pip-away" }
    }

    func pictureInPictureCheckTick(_ host: any ARWindowHostAPI) {
        func step(_ description: String) {
            PictureInPictureCheck.progress.record(phase: browserCheckPhase, attempts: browserCheckAttempts, step: description)
        }
        func advance() {
            browserCheckPhase += 1
            step("waiting for next PiP tick")
        }
        guard let path = ProcessInfo.processInfo.environment["ARARAT_PIP_FIXTURE"],
              FileManager.default.fileExists(atPath: path) else {
            finishBrowserCheck(ok: false, values: ["error": "PiP fixture missing"])
            return
        }
        if browserCheckPhase == 0 {
            step("waiting for seed row")
            guard let row = sliceRows.first(where: { $0.url != nil }) else { return }
            pipMouseMonitor = NSEvent.addLocalMonitorForEvents(matching: [.mouseMoved, .mouseEntered, .mouseExited, .leftMouseDown, .leftMouseUp]) { [weak self] event in
                guard let self, let probe = self.pipResults["probe"] as? [String: Any],
                      let number = probe["window_number"] as? Int else { return event }
                let target = event.cgEvent?.getIntegerValueField(.eventSourceUserData)
                if event.windowNumber == number || target == Int64(number) {
                    PictureInPictureCheck.trace("received type=\(event.type.rawValue) window=\(event.windowNumber) target=\(target ?? 0) location=\(event.locationInWindow)")
                }
                return event
            }
            browserCheckSeedID = row.id
            advance()
            selectCheckSeed(row)
            return
        }
        if browserCheckPhase == 14 && ProcessInfo.processInfo.systemUptime >= pipRestoreDeadline {
            let wait = PictureInPictureCheck.progress.failure()["step"] as? String ?? "unknown"
            finishBrowserCheck(ok: false, values: pipResults.merging([
                "error": "Restored PiP video did not show changing pixels within 10 seconds",
                "restore_wait": wait
            ]) { _, new in new })
            return
        }
        step("waiting for active seed tab")
        let attempt = browserCheckAttempts
        let tabs = host.tabs() as? [any ARTabAPI]
        let seedTab = tabs?.first { $0.itemId == browserCheckSeedID }
        if browserCheckPhase == 9 {
            let active = tabs?.first { $0.itemId != nil && $0.itemId == host.activeItemId() }
            let target = seedTab?.checkNavigationState()
            let status = "seedItem=\(browserCheckSeedID ?? "-") seedLive=\(seedTab?.liveId ?? "-") activeLive=\(active?.liveId ?? "-") activeURL=\(active?.url ?? "-")"
            let frame = "primaryFrame=\(target?["primary_frame"] ?? "-") frameURL=\(target?["frame_url"] ?? "-") visibility=\(target?["visibility"] ?? "-")"
            FileHandle.standardError.write(Data("ararat-trace: pip phase=9 attempt=\(attempt) \(status) \(frame)\n".utf8))
        }
        guard let tabs, let tab = seedTab else { return }
        let onSeed = host.activeItemId() == browserCheckSeedID
        if browserCheckPhase < 9 && !onSeed { return }
        let variant = ProcessInfo.processInfo.environment["ARARAT_PIP_VARIANT"]
        var fixture = URL(fileURLWithPath: path)
        if let variant {
            guard ["av", "video-only"].contains(variant) else {
                finishBrowserCheck(ok: false, values: ["error": "unknown PiP fixture variant"])
                return
            }
            fixture.append(queryItems: [URLQueryItem(name: "variant", value: variant)])
            pipResults["variant"] = variant
        }
        let url = fixture.absoluteString
        if browserCheckPhase == 1 {
            step("waiting for loaded seed and fixture navigation")
            guard !tab.isLoading, tab.navigationCount > 0 else { return }
            guard let target = host.navigationTarget(), target["live"] as? String == tab.liveId,
                  host.navigateURL(url, target: target) else { return }
            advance()
            return
        }
        step("waiting for loaded fixture URL")
        guard tab.url == url, !tab.isLoading else { return }
        step("reading PiP window probe")
        let probe = host.checkPictureInPictureWindow()
        pipResults["title"] = tab.title
        pipResults["probe"] = probe
        if (6...7).contains(browserCheckPhase) {
            pipResults["key_window_number"] = NSApp.keyWindow?.windowNumber as Any? ?? NSNull()
        }
        let stock = host.checkStockBrowsers()
        let access = CheckWindowWait.canPostHID()
        if tab.title.hasPrefix("error-") || stock != 0 || !access {
            let error = tab.title.hasPrefix("error-") ? tab.title : (stock != 0 ? "unexpected stock browser" : "HID posting denied")
            finishBrowserCheck(ok: false, values: ["error": error])
            return
        }
        step("reading on-screen windows")
        guard let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]] else { return }
        let pid = ProcessInfo.processInfo.processIdentifier
        func clickButton(y: CGFloat, on target: (any ARTabAPI)? = nil, requireAudible: Bool = false) -> Bool {
            step("locating active fixture window for click at y=\(y)")
            let target = target ?? tab
            guard let view = target.view, let window = view.window, let top = NSScreen.screens.first?.frame.maxY,
                  NSApp.isActive else { return false }
            let local = CGPoint(x: 60, y: view.isFlipped ? y : view.bounds.height - y)
            let screen = window.convertPoint(toScreen: view.convert(local, to: nil))
            let point = CGPoint(x: screen.x, y: top - screen.y)
            step("checking frontmost window and creating HID click at y=\(y)")
            guard NSWindow.windowNumber(at: screen, belowWindowWithWindowNumber: 0) == window.windowNumber,
                  let down = WindowDragCheckState.mouseEvent(.leftMouseDown, at: point),
                  let up = WindowDragCheckState.mouseEvent(.leftMouseUp, at: point) else { return false }
            guard !requireAudible || target.checkPipAudible() else { return false }
            CheckWindowWait.postHID(down)
            CheckWindowWait.postHID(up)
            return true
        }
        func capture(_ name: String, document: Bool) -> Bool {
            let previous = pipResults[name] as? [String: Any]
            if let different = previous?["different_pixels"] as? Int, different > 0,
               let number = previous?["window_number"] as? Int, probe["window_number"] as? Int == number { return true }
            let first = document ? nil : pipFirstVideoFrame
            let interval = first.map { ProcessInfo.processInfo.systemUptime - $0.capturedAt }
            step("waiting for second video frame")
            guard interval.map({ $0 >= 0.5 }) ?? true else { return false }
            step("locating the PiP capture window and its screen")
            guard let (window, screenBounds) = PictureInPictureCheck.captureTarget(probe: probe, windows: NSApp.windows) else { return false }
            let ownWindows = windows.filter { $0[kCGWindowOwnerPID as String] as? Int32 == pid }
            let rows = ownWindows.map { [$0[kCGWindowNumber as String], $0[kCGWindowLayer as String], $0[kCGWindowBounds as String]] }
            step("matching PiP window: opener=\(tab.liveId) probe=\(probe) windows(number,layer,bounds)=\(rows) screen=\(screenBounds)")
            guard var observation = PictureInPictureCheck.window(probe: probe, opener: tab.liveId, document: document,
                    windows: windows, pid: pid, screen: screenBounds),
                  let number = observation["window_number"] as? Int else { return false }
            pipCapturing = true
            defer { pipCapturing = false }
            let screenshot = first == nil ? name : "\(name)-second"
            step("saving \(screenshot) screenshot and view tree for window \(number)")
            guard let path = promptScreenScreenshot(window, name: "pip-\(screenshot)", withoutShadow: true) else { return false }
            step("reading pixels from \(path)")
            guard let data = try? Data(contentsOf: URL(fileURLWithPath: path)),
                  let image = NSBitmapImageRep(data: data)?.cgImage,
                  let pixels = PictureInPictureCheck.pixels(image, video: !document),
                  let reference = pixels.first else { return false }
            let nonUniform = pixels.lazy.filter { $0 != reference }.count
            if browserCheckPhase == 14 && nonUniform == 0 { return false }
            observation["image"] = previous?["image"] ?? path
            observation["nonuniform_pixels"] = previous?["nonuniform_pixels"] ?? nonUniform
            if let first, let interval {
                let sameWindow = first.windowNumber == number && first.width == image.width && first.height == image.height
                let different = sameWindow ? PictureInPictureCheck.differentPixels(first.pixels, pixels) : 0
                observation["second_image"] = path
                observation["second_nonuniform_pixels"] = nonUniform
                observation["different_pixels"] = different
                observation["capture_interval_seconds"] = interval
            }
            pipResults[name] = observation
            if !document && first == nil {
                pipFirstVideoFrame = (number, image.width, image.height, ProcessInfo.processInfo.systemUptime, pixels)
                return false
            }
            guard nonUniform > 0, (observation["nonuniform_pixels"] as? Int ?? 0) > 0,
                  document || (observation["different_pixels"] as? Int ?? 0) > 0 else {
                if browserCheckPhase == 14 { return false }
                pipResults["error"] = "PiP image is uniform, unchanged, or from a different window or size"
                finishBrowserCheck(ok: false, values: pipResults)
                return false
            }
            return true
        }
        func checkVideoControls() -> Bool {
            guard let number = probe["window_number"] as? Int,
                  let window = NSApp.windows.first(where: { $0.windowNumber == number }),
                  let top = NSScreen.screens.first?.frame.maxY else { return false }
            let center = CGPoint(x: window.frame.midX, y: window.frame.midY)
            let controlStep = pipResults["controls_step"] as? String
            step("waiting for PiP controls step: \(controlStep ?? "pause")")
            let controls = probe["controls"] as? [[String: Any]] ?? []
            let nextTrack = controls.first { $0["name"] as? String == "Next track" }?["enabled"] as? Bool
            let state = "step=\(controlStep ?? "pause") window=\(number) drawn=\(controls.count) nextTrack=\(nextTrack.map(String.init) ?? "missing")"
            if state != pipControlsTrace {
                pipControlsTrace = state
                PictureInPictureCheck.trace(state)
            }
            switch controlStep {
            case nil, "resume":
                let point = CGPoint(x: center.x, y: top - center.y)
                guard PictureInPictureCheck.hasEnabledControl(at: point, probe: probe) else {
                    _ = overlayInput(center, in: window, hover: true)
                    return false
                }
                guard overlayInput(center, in: window) else { return false }
                pipResults["controls_step"] = controlStep == nil ? "wait-paused" : "wait-playing"
            case "wait-paused", "wait-playing":
                let paused = pipResults["controls_step"] as? String == "wait-paused"
                guard browserCheckAttempts.isMultiple(of: 5) else { return false }
                tab.checkPipPlayback { [weak self] json in
                    guard let self, self.browserCheckPhase == 3,
                          self.pipResults["controls_step"] as? String == (paused ? "wait-paused" : "wait-playing"),
                          let sample = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any],
                          sample["in_pip"] as? Bool == true, sample["paused"] as? Bool == paused else { return }
                    self.pipResults[paused ? "controls_paused" : "controls_resumed"] = sample
                    self.pipResults["controls_step"] = paused ? "resume" : "actions"
                }
            case "actions":
                guard let controls = probe["controls"] as? [[String: Any]] else { return false }
                let names = ["Next track", "Skip Ad", "Live Caption"]
                guard names.allSatisfy({ name in controls.contains { $0["name"] as? String == name } }) else {
                    _ = overlayInput(center, in: window, hover: true)
                    return false
                }
                let rects = controls.map { PictureInPictureCheck.rect($0) }
                for (index, rect) in rects.enumerated() where rects[(index + 1)...].contains(where: { !$0.intersection(rect).isEmpty }) {
                    pipResults["controls_layout"] = controls
                    pipResults["error"] = "PiP controls overlap: \(controls[index]["name"] ?? "")"
                    finishBrowserCheck(ok: false, values: pipResults)
                    return false
                }
                pipResults["controls_layout"] = controls
                pipResults["controls_step"] = "click-nexttrack"
            case "click-nexttrack", "click-skipad", "click-caption-open", "click-caption-close":
                let target = pipResults["controls_step"] as? String ?? ""
                let name = target == "click-nexttrack" ? "Next track" : target == "click-skipad" ? "Skip Ad" : "Live Caption"
                let originalBounds: CGRect?
                if target == "click-caption-close" {
                    let layout = pipResults["controls_layout"] as? [[String: Any]] ?? []
                    guard let button = PictureInPictureCheck.control(named: name, in: layout) else { return false }
                    originalBounds = PictureInPictureCheck.rect(button)
                } else {
                    originalBounds = nil
                }
                guard let control = PictureInPictureCheck.control(named: name, in: controls, matching: originalBounds),
                      control["enabled"] as? Bool == true else {
                    _ = overlayInput(center, in: window, hover: true)
                    return false
                }
                let rect = PictureInPictureCheck.rect(control)
                guard overlayInput(CGPoint(x: rect.midX, y: top - rect.midY), in: window) else { return false }
                pipResults["controls_step"] = "wait-" + target.dropFirst("click-".count)
            case "wait-nexttrack", "wait-skipad":
                let action = String((pipResults["controls_step"] as? String ?? "").dropFirst("wait-".count))
                guard browserCheckAttempts.isMultiple(of: 5) else { return false }
                tab.checkPipPlayback { [weak self] json in
                    guard let self, self.browserCheckPhase == 3, self.pipResults["controls_step"] as? String == "wait-" + action,
                          let sample = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any],
                          sample["in_pip"] as? Bool == true, sample[action] as? Int == 1 else { return }
                    self.pipResults["controls_" + action] = sample
                    self.pipResults["controls_step"] = action == "nexttrack" ? "click-skipad" : "click-caption-open"
                }
            case "wait-caption-open", "wait-caption-close":
                let open = pipResults["controls_step"] as? String == "wait-caption-open"
                switch PictureInPictureCheck.captionTransition(controls: controls, opening: open) {
                case .revealControls:
                    _ = overlayInput(center, in: window, hover: true)
                    return false
                case .wait:
                    return false
                case .confirmed(let next):
                    pipResults[open ? "caption_open_next_track" : "caption_closed_next_track"] = next
                    pipResults["controls_step"] = open ? "click-caption-close" : "done"
                }
            case "done": return true
            default: return false
            }
            return false
        }
        func closed(_ name: String) -> Bool {
            guard let observation = pipResults[name] as? [String: Any], let number = observation["window_number"] as? Int else { return false }
            return probe.isEmpty && !windows.contains { $0[kCGWindowNumber as String] as? Int == number }
        }
        let away = tabs.contains { $0.itemId != nil && $0.itemId == host.activeItemId() && $0.url == url + "#pip-away" }
        func overlayInput(_ screenPoint: CGPoint, in window: NSWindow, hover: Bool = false) -> Bool {
            guard let top = NSScreen.screens.first?.frame.maxY else { return false }
            let pointer = NSEvent.mouseLocation
            var target = screenPoint
            if hover && abs(target.x - pointer.x) < 1 && abs(target.y - pointer.y) < 1 {
                target.x += 4
            }
            let hit = NSWindow.windowNumber(at: target, belowWindowWithWindowNumber: 0)
            guard hit == window.windowNumber else {
                if attempt.isMultiple(of: 5) {
                    PictureInPictureCheck.trace("input blocked hover=\(hover) window=\(window.windowNumber) hit=\(hit) target=\(target)")
                }
                return false
            }
            let point = CGPoint(x: target.x, y: top - target.y)
            let previous = hover ? CGPoint(x: pointer.x, y: top - pointer.y) : nil
            let types: [CGEventType] = hover ? [.mouseMoved] : [.leftMouseDown, .leftMouseUp]
            let events = types.compactMap { WindowDragCheckState.mouseEvent($0, at: point, from: previous) }
            guard events.count == types.count else { return false }
            PictureInPictureCheck.trace("posting hover=\(hover) window=\(window.windowNumber) target=\(target)")
            for event in events {
                event.setIntegerValueField(.eventSourceUserData, value: Int64(window.windowNumber))
                CheckWindowWait.postHID(event)
            }
            return true
        }
        func typeKey(_ code: CGKeyCode, text: String? = nil) -> Bool {
            step("sending key \(code): active=\(NSApp.isActive) key=\(String(describing: NSApp.keyWindow?.windowNumber)) probe=\(probe)")
            guard let number = probe["window_number"] as? Int, NSApp.isActive, NSApp.keyWindow?.windowNumber == number,
                  let events = SettingsATCInput.events(code: code, text: text) else { return false }
            events.forEach(CheckWindowWait.postHID)
            return true
        }
        step("waiting for PiP fixture state: title=\(tab.title) probe=\(probe)")
        switch browserCheckPhase {
        case 2:
            guard probe.isEmpty, tab.title == "pip-ready", clickButton(y: 24) else { return }
        case 3:
            let inline = variant != nil && pipResults["pip_requested"] == nil
            let prefix = inline ? "inline" : "playback"
            if inline, pipResults["inline_elapsed"] != nil, tab.title == "video-inline-playing" {
                if variant == "av", pipResults["occluded"] == nil {
                    browserCheckPhase = 19
                    return
                }
                if variant == "av", pipResults["private_ask"] == nil {
                    browserCheckPhase = 21
                    return
                }
                if pipResults["auto_checked"] == nil {
                    step("waiting for audible playback before leaving the normal tab")
                    if variant != "av" { EngineSiteSettingsHost.apply(.board.replacing(.autoPictureInPicture, with: .allow)) }
                    guard clickButton(y: 120, requireAudible: variant == "av") else { return }
                    if variant == "av" { pipResults["normal_departure_audible"] = true }
                    browserCheckPhase = 9
                    return
                }
                if clickButton(y: 24) { pipResults["pip_requested"] = true }
                return
            }
            let needsSample = inline || tab.title != "video-playing" || (variant != nil && pipResults["playback_first"] == nil)
            if needsSample, browserCheckAttempts.isMultiple(of: inline || variant != nil ? 10 : 50),
               pipResults["playback_read"] as? String != "pending" {
                pipResults["playback_read"] = "pending"
                tab.checkPipPlayback { [weak self] json in
                    guard let self, self.browserCheckPhase == 3 else { return }
                    guard let sample = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any] else {
                        self.pipResults["playback_read"] = "unavailable"
                        return
                    }
                    self.pipResults["playback_read"] = "received"
                    let now = ProcessInfo.processInfo.systemUptime
                    FileHandle.standardError.write(Data("ararat-trace: pip \(prefix) uptime=\(now) \(json)\n".utf8))
                    if inline {
                        guard sample["title"] as? String == "video-inline-playing", sample["in_pip"] as? Bool == false else { return }
                        if let first = self.pipResults["inline_start_uptime"] as? TimeInterval {
                            if now - first >= 2 { self.pipResults["inline_elapsed"] = now - first }
                        } else {
                            self.pipResults["inline_start_uptime"] = now
                        }
                    } else if variant != nil && sample["in_pip"] as? Bool != true { return }
                    self.pipResults["\(prefix)_first"] = self.pipResults["\(prefix)_first"] ?? sample
                    self.pipResults["\(prefix)_latest"] = sample
                }
            }
            guard !inline, variant == nil || pipResults["playback_first"] != nil, tab.title == "video-playing",
                  capture("video", document: false), checkVideoControls() else { return }
            if variant == nil {
                host.checkNavigate(url + "#pip-away", disposition: "foreground")
            } else {
                step("looking up the existing #pip-away row")
                guard let row = pipAwayRow(url) else { return }
                selectCheckSeed(row)
            }
            browserCheckPhase = 11
            return
        case 4:
            guard tab.title == "opener-typed", closed("video"), clickButton(y: 72) else { return }
        case 5:
            guard probe["opener"] as? String == tab.liveId, probe["document"] as? Bool == true else { return }
            if pipDocumentDeadline == nil { pipDocumentDeadline = Date().addingTimeInterval(5) }
            guard let deadline = pipDocumentDeadline, Date() <= deadline else {
                finishBrowserCheck(ok: false, values: pipResults.merging(["error": "Document PiP size or window timeout"]) { _, new in new })
                return
            }
            guard tab.title == "document-400x240", capture("document", document: true) else { return }
        case 6:
            guard typeKey(7, text: "x") else { return }
        case 7:
            guard tab.title == "document-typed", typeKey(36) else { return }
        case 8:
            guard tab.title == "document-closed", closed("document") else { return }
            finishBrowserCheck(ok: true, values: pipResults)
            return
        case 9:
            let seed = pipSeedRow
            let elapsed = pipResults["away_at"] as? Double
            let wait = elapsed.map { ProcessInfo.processInfo.systemUptime - $0 } ?? 0
            FileHandle.standardError.write(Data("ararat-trace: pip phase=9 attempt=\(attempt) away=\(away) seconds=\(wait) poll=\(attempt.isMultiple(of: 5)) seedRow=\(seed != nil) windowProbe=\(probe)\n".utf8))
            guard away else {
                let active = tabs.first { $0.itemId == host.activeItemId() }
                step("waiting for foreground #pip-away tab: seed=\(tab.liveId) active=\(active?.liveId ?? "-") url=\(active?.url ?? "-")")
                return
            }
            let now = ProcessInfo.processInfo.systemUptime
            if pipResults["away_at"] == nil { pipResults["away_at"] = now }
            if variant == "av" {
                if probe.isEmpty, browserCheckAttempts.isMultiple(of: 10) {
                    tab.checkPipPlayback { json in
                        FileHandle.standardError.write(Data("ararat-trace: pip phase=9 attempt=\(attempt) waiting sample=\(json)\n".utf8))
                    }
                }
                guard probe["widget"] as? String == "AraratVideoOverlayWindow",
                      probe["opener"] as? String == tab.liveId else { return }
                pipResults["automatic"] = probe
            } else {
                guard probe.isEmpty else {
                    finishBrowserCheck(ok: false, values: ["error": "silent video entered automatic PiP"])
                    return
                }
                guard now - (pipResults["away_at"] as? Double ?? now) >= 6 else { return }
            }
            guard browserCheckAttempts.isMultiple(of: 5),
                  let seed else { return }
            step("reading background playback from seed \(tab.liveId)")
            FileHandle.standardError.write(Data("ararat-trace: pip phase=9 attempt=\(attempt) JS dispatched seed=\(tab.liveId)\n".utf8))
            tab.checkPipPlayback { [weak self] json in
                FileHandle.standardError.write(Data("ararat-trace: pip phase=9 attempt=\(attempt) JS completed seed=\(tab.liveId) result=\(json.isEmpty ? "no renderer result" : json)\n".utf8))
                guard let self, self.browserCheckPhase == 9 else { return }
                guard let sample = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any],
                      PictureInPictureCheck.matchesAwayPlayback(sample, expectsPiP: variant == "av") else { return }
                self.pipResults["away_playback"] = sample
                self.browserCheckPhase = 10
                self.selectCheckSeed(seed)
            }
            return
        case 10:
            guard onSeed, probe.isEmpty, browserCheckAttempts.isMultiple(of: 5) else { return }
            tab.checkPipPlayback { [weak self] json in
                guard let self, self.browserCheckPhase == 10,
                      let sample = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any],
                      sample["visibility"] as? String == "visible", sample["paused"] as? Bool == false,
                      sample["entries"] as? Int == (variant == "av" ? 1 : 0),
                      sample["exits"] as? Int == (variant == "av" ? 1 : 0) else { return }
                self.pipResults["auto_checked"] = sample
                self.browserCheckPhase = 3
            }
            return
        case 11...16:
            guard away else {
                let active = tabs.first { $0.itemId != nil && $0.itemId == host.activeItemId() }
                step("waiting for foreground #pip-away tab: active=\(active?.url ?? "-") selection=\(checkSeedSelectionStage)")
                return
            }
            step("waiting for the original video PiP window: probe=\(probe)")
            guard let video = pipResults["video"] as? [String: Any],
                  let number = video["window_number"] as? Int, probe["window_number"] as? Int == number,
                  probe["opener"] as? String == tab.liveId,
                  let window = NSApp.windows.first(where: { $0.windowNumber == number }),
                  let screen = window.screen else { return }
            let frame = window.frame
            switch browserCheckPhase {
            case 11, 12:
                guard overlayInput(CGPoint(x: frame.maxX - 120, y: frame.maxY - 20), in: window,
                                   hover: browserCheckPhase == 11) else { return }
                pipResults["before_minimize"] = NSStringFromRect(frame)
            case 13:
                let edge = frame.intersection(screen.frame)
                guard edge.width > 0, edge.width <= 51,
                      overlayInput(CGPoint(x: edge.midX, y: edge.midY), in: window) else { return }
                pipResults["tucked"] = NSStringFromRect(frame)
                pipFirstVideoFrame = nil
                pipRestoreDeadline = ProcessInfo.processInfo.systemUptime + 10
            case 14:
                step("waiting for the PiP window to return to its original frame")
                guard NSStringFromRect(frame) == pipResults["before_minimize"] as? String else { return }
                if attempt.isMultiple(of: 5) {
                    tab.checkPipPlayback { [weak self] json in
                        guard let self, self.browserCheckPhase == 14,
                              let sample = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any] else { return }
                        self.pipResults["restored_playback"] = sample
                        PictureInPictureCheck.trace("restored playback \(json)")
                    }
                }
                step("waiting for restored video without playback controls")
                if frame.contains(NSEvent.mouseLocation) {
                    guard let top = NSScreen.screens.first?.frame.maxY else { return }
                    let x = frame.midX < screen.frame.midX ? screen.frame.maxX - 1 : screen.frame.minX + 1
                    guard let event = WindowDragCheckState.mouseEvent(.mouseMoved, at: CGPoint(x: x, y: top - frame.midY)) else { return }
                    CheckWindowWait.postHID(event)
                    return
                }
                guard let controls = probe["controls"] as? [[String: Any]],
                      !controls.contains(where: { $0["name"] as? String == "Next track" }),
                      capture("restored_video", document: false) else { return }
                pipResults["restored"] = NSStringFromRect(frame)
            default:
                guard overlayInput(CGPoint(x: frame.minX + 56, y: frame.maxY - 20), in: window,
                                   hover: browserCheckPhase == 15) else { return }
            }
        case 17:
            guard onSeed, tab.view?.window?.isKeyWindow == true, closed("video"), tab.title == "video-closed" else { return }
            guard let keys = SettingsATCInput.events(code: 7, text: "x") else { return }
            keys.forEach(CheckWindowWait.postHID)
        case 18:
            guard onSeed, tab.title == "opener-typed", tab.view?.window?.isKeyWindow == true else { return }
            pipResults["back_to_tab"] = tab.liveId
            browserCheckPhase = 4
            return
        case 19, 20:
            guard let window = tab.view?.window, host.activeItemId() == browserCheckSeedID else { return }
            if browserCheckPhase == 19 {
                step("waiting for audible playback before covering the normal window")
                let cover = NSWindow(contentRect: window.frame, styleMask: .borderless, backing: .buffered, defer: false)
                cover.isReleasedWhenClosed = false
                cover.isOpaque = true
                cover.backgroundColor = .black
                cover.level = window.level
                guard tab.checkPipAudible() else { return }
                cover.order(.above, relativeTo: window.windowNumber)
                pipCover = cover
                pipResults["occlusion_audible"] = true
            } else {
                step("waiting for six seconds of page occlusion without PiP")
                guard probe.isEmpty else {
                    finishBrowserCheck(ok: false, values: pipResults.merging(["error": "occluded window entered automatic PiP"]) { _, new in new })
                    return
                }
                guard !window.occlusionState.contains(.visible) else {
                    pipResults.removeValue(forKey: "occluded_at")
                    return
                }
                guard browserCheckAttempts.isMultiple(of: 5) else { return }
                tab.checkPipPlayback { [weak self] json in
                    guard let self, self.browserCheckPhase == 20, self.pipCover != nil,
                          !window.occlusionState.contains(.visible), host.activeItemId() == self.browserCheckSeedID,
                          let sample = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any],
                          sample["in_pip"] as? Bool == false, sample["entries"] as? Int == 0 else { return }
                    guard sample["visibility"] as? String == "hidden" else {
                        self.pipResults.removeValue(forKey: "occluded_at")
                        return
                    }
                    let now = ProcessInfo.processInfo.systemUptime
                    guard let started = self.pipResults["occluded_at"] as? TimeInterval else {
                        self.pipResults["occluded_at"] = now
                        return
                    }
                    guard now - started >= 6 else { return }
                    self.pipResults["occluded"] = sample
                    self.pipCover?.orderOut(nil)
                    self.pipCover = nil
                    self.browserCheckPhase = 3
                }
                return
            }
        case 21:
            host.checkCreateIncognito()
        case 22...25:
            step("waiting for attached private browser in phase \(browserCheckPhase)")
            guard let privateHost = children.first(where: { $0.isPrivateWindow && $0.host != nil })?.host,
                  privateHost.isPrivateWindow(), privateHost.hasBrowser() else { return }
            let privateTabs = privateHost.tabs() as? [any ARTabAPI] ?? []
            let privateTab = privateTabs.first { $0.url == url }
            let now = ProcessInfo.processInfo.systemUptime
            switch browserCheckPhase {
            case 22:
                step("waiting for initial private tab before navigating to PiP fixture")
                guard let initial = privateTabs.first, !initial.url.isEmpty, !initial.isLoading else { return }
                privateHost.checkNavigate(url, disposition: "current")
            case 23:
                let window = privateHost.window()
                step("waiting for private PiP key window \(window.windowNumber), app key \(NSApp.keyWindow?.windowNumber.description ?? "none")")
                guard CheckWindowWait.keyWindowReady(NSApp.isActive && window.isKeyWindow, retry: {
                    if !NSApp.isActive { NSApp.activate(ignoringOtherApps: true) }
                    window.makeKeyAndOrderFront(nil)
                }) else { return }
                step("waiting for private PiP fixture: urls=\(privateTabs.map(\.url)) title=\(privateTab?.title ?? "missing") " +
                     "loading=\(privateTab?.isLoading.description ?? "unknown")")
                guard let privateTab, !privateTab.isLoading, privateTab.title == "pip-ready",
                      clickButton(y: 24, on: privateTab) else { return }
            case 24:
                step("waiting for private inline playback: title=\(privateTab?.title ?? "missing")")
                guard let privateTab, privateTab.title == "video-inline-playing" else { return }
                if pipResults["private_inline_at"] == nil { pipResults["private_inline_at"] = now }
                step("waiting for audible playback before leaving the private tab")
                guard now - (pipResults["private_inline_at"] as? Double ?? now) >= 2,
                      let item = privateTab.itemId, privateHost.activeItemId() == item,
                      clickButton(y: 120, on: privateTab, requireAudible: true) else { return }
                pipResults["private_departure_audible"] = true
            default:
                guard let privateTab, privateTabs.contains(where: { $0.itemId != nil && $0.itemId == privateHost.activeItemId() && $0.url == url + "#pip-away" }) else { return }
                if pipResults["private_away_at"] == nil { pipResults["private_away_at"] = now }
                guard privateHost.checkPictureInPictureWindow().isEmpty, probe.isEmpty else {
                    finishBrowserCheck(ok: false, values: pipResults.merging(["error": "private window with Ask entered automatic PiP"]) { _, new in new })
                    return
                }
                guard now - (pipResults["private_away_at"] as? Double ?? now) >= 6, browserCheckAttempts.isMultiple(of: 5) else { return }
                privateTab.checkPipPlayback { [weak self] json in
                    guard let self, self.browserCheckPhase == 25,
                          let sample = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any],
                          sample["visibility"] as? String == "hidden", sample["paused"] as? Bool == false,
                          sample["in_pip"] as? Bool == false, sample["entries"] as? Int == 0 else { return }
                    self.pipResults["private_ask"] = sample
                    privateHost.close()
                    self.browserCheckPhase = 26
                }
                return
            }
        case 26:
            guard !children.contains(where: { $0.isPrivateWindow && $0.host != nil }), let window = tab.view?.window else { return }
            NSApp.activate(ignoringOtherApps: true)
            window.makeKeyAndOrderFront(nil)
            guard window.isKeyWindow, onSeed else { return }
            browserCheckPhase = 3
            return
        default:
            finishBrowserCheck(ok: false, values: ["error": "unknown PiP phase"])
            return
        }
        advance()
    }
}
