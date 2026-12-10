import AppKit
import AraratEngineAPI
import os

enum PictureInPictureCheck {
    static let progress = OSAllocatedUnfairLock(initialState: (phase: 0, attempts: 0, step: "waiting for first PiP tick"))

    static func failure() -> [String: Any] {
        let last = progress.withLock { $0 }
        return ["phase": last.phase, "attempts": last.attempts, "error": last.step]
    }

    static func window(probe: [String: Any], opener: String, document: Bool,
                       windows: [[String: Any]], pid: Int32, screen: CGRect) -> [String: Any]? {
        let floating = windows.filter {
            $0[kCGWindowOwnerPID as String] as? Int32 == pid && $0[kCGWindowLayer as String] as? Int == 3
        }
        guard probe["opener"] as? String == opener, probe["document"] as? Bool == document,
              let number = probe["window_number"] as? Int, number > 0,
              document ? probe["frame"] as? String == "DocumentPipFrameView"
                       : probe["widget"] as? String == "PictureInPictureWindow",
              floating.count == 1, let row = floating.first, row[kCGWindowNumber as String] as? Int == number,
              let bounds = row[kCGWindowBounds as String] as? NSDictionary,
              let rect = CGRect(dictionaryRepresentation: bounds), !rect.isEmpty, screen.contains(rect) else { return nil }
        return probe.merging(["bounds": bounds, "level": 3, "pid": pid]) { _, new in new }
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

    static func differentPixels(_ first: [UInt32], _ second: [UInt32]) -> Int {
        zip(first, second).lazy.filter { $0.0 != $0.1 }.count
    }
}

extension Runtime {
    func pictureInPictureCheckTick(_ host: any ARWindowHostAPI) {
        func step(_ description: String) {
            let state = (browserCheckPhase, browserCheckAttempts, description)
            PictureInPictureCheck.progress.withLock { $0 = state }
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
            browserCheckSeedID = row.id
            advance()
            selectCheckSeed(row)
            return
        }
        step("waiting for active seed tab")
        guard let tab = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == browserCheckSeedID }),
              host.activeItemId() == browserCheckSeedID else { return }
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
        func clickButton(y: CGFloat) -> Bool {
            step("locating active fixture window for click at y=\(y)")
            guard let view = tab.view, let window = view.window, let top = NSScreen.screens.first?.frame.maxY,
                  NSApp.isActive else { return false }
            let local = CGPoint(x: 60, y: view.isFlipped ? y : view.bounds.height - y)
            let screen = window.convertPoint(toScreen: view.convert(local, to: nil))
            let point = CGPoint(x: screen.x, y: top - screen.y)
            step("checking frontmost window and creating HID click at y=\(y)")
            guard NSWindow.windowNumber(at: screen, belowWindowWithWindowNumber: 0) == window.windowNumber,
                  let down = WindowDragCheckState.mouseEvent(.leftMouseDown, at: point),
                  let up = WindowDragCheckState.mouseEvent(.leftMouseUp, at: point) else { return false }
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
            step("locating fixture screen")
            guard let screen = tab.view?.window?.screen?.frame, let top = NSScreen.screens.first?.frame.maxY else { return false }
            let screenBounds = CGRect(x: screen.minX, y: top - screen.maxY, width: screen.width, height: screen.height)
            let ownWindows = windows.filter { $0[kCGWindowOwnerPID as String] as? Int32 == pid }
            let rows = ownWindows.map { [$0[kCGWindowNumber as String], $0[kCGWindowLayer as String], $0[kCGWindowBounds as String]] }
            step("matching PiP window: opener=\(tab.liveId) probe=\(probe) windows(number,layer,bounds)=\(rows) screen=\(screenBounds)")
            guard var observation = PictureInPictureCheck.window(probe: probe, opener: tab.liveId, document: document,
                    windows: windows, pid: pid, screen: screenBounds),
                  let number = observation["window_number"] as? Int else { return false }
            step("locating AppKit window \(number)")
            guard let window = NSApp.windows.first(where: { $0.windowNumber == number }) else { return false }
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
                pipResults["error"] = "PiP image is uniform, unchanged, or from a different window or size"
                finishBrowserCheck(ok: false, values: pipResults)
                return false
            }
            return true
        }
        func closed(_ name: String) -> Bool {
            guard let observation = pipResults[name] as? [String: Any], let number = observation["window_number"] as? Int else { return false }
            return probe.isEmpty && !windows.contains { $0[kCGWindowNumber as String] as? Int == number }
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
            guard !inline, variant == nil || pipResults["playback_first"] != nil, tab.title == "video-playing", capture("video", document: false), clickButton(y: 24) else { return }
        case 4:
            guard tab.title == "video-closed", closed("video"), clickButton(y: 72) else { return }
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
        default:
            finishBrowserCheck(ok: false, values: ["error": "unknown PiP phase"])
            return
        }
        advance()
    }
}
