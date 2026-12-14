import Foundation

struct RestoreBubbleCapture {
    let visible: Bool
    private let state: [String: Any]
    private var frame: NSRect?
    private var widthOK: Bool?
    private var heightOK: Bool?
    private var anchorOK: Bool?
    private var windowMatched: Bool?
    private var failure: ScreenCaptureFailure?
    private(set) var screenshot: String?

    init<Window>(state: [String: Any], nearAnchor: (NSRect) -> Bool,
                 findWindow: (NSRect) -> Window?, capture: (Window, NSRect) -> Result<String, ScreenCaptureFailure>?) {
        self.state = state
        visible = state["visible"] as? Bool == true
        guard visible else { return }
        let frame = NSRectFromString(state["frame"] as? String ?? "")
        self.frame = frame
        widthOK = frame.width > 0
        guard widthOK == true else { return }
        heightOK = frame.height > 0
        guard heightOK == true else { return }
        anchorOK = nearAnchor(frame)
        guard anchorOK == true else { return }
        let window = findWindow(frame)
        windowMatched = window != nil
        guard let window, let result = capture(window, frame) else { return }
        switch result {
        case .success(let path): screenshot = path
        case .failure(let error): failure = error
        }
    }

    var diagnostics: [String: Any] {
        var result: [String: Any] = [
            "state": state,
            "visible": visible,
            "width": frame?.width as Any? ?? NSNull(),
            "height": frame?.height as Any? ?? NSNull(),
            "width_ok": widthOK as Any? ?? NSNull(),
            "height_ok": heightOK as Any? ?? NSNull(),
            "anchor_ok": anchorOK as Any? ?? NSNull(),
            "window_matched": windowMatched as Any? ?? NSNull(),
            "screenshot_ok": failure != nil || screenshot != nil ? (screenshot != nil) as Any : NSNull(),
            "screenshot": screenshot as Any? ?? NSNull()
        ]
        if let failure {
            result["screenshot_failure"] = failure.stage
            if case .exit(let status) = failure { result["screenshot_exit_status"] = status }
        }
        return result
    }
}

struct RestoreBubbleWait {
    private let start: TimeInterval
    private var windowNumber: Int?
    private var opaqueFrame: NSRect?
    private var attempts: [[String: Any]] = []
    private(set) var diagnostics: [String: Any] = [:]

    init(start: TimeInterval = ProcessInfo.processInfo.systemUptime) {
        self.start = start
    }

    mutating func tick<Window>(state: [String: Any], nearAnchor: (NSRect) -> Bool,
                               findWindow: (NSRect) -> (window: Window, number: Int, alpha: CGFloat)?,
                               now: () -> TimeInterval = { ProcessInfo.processInfo.systemUptime },
                               capture: (Window) -> Result<String, ScreenCaptureFailure>) -> (sample: RestoreBubbleCapture, waiting: Bool) {
        let deadline = start + 2
        let expired = now() >= deadline
        var waiting = false
        var stage = "geometry"
        var alpha: CGFloat?
        let sample = RestoreBubbleCapture(state: state, nearAnchor: nearAnchor, findWindow: findWindow) { match, frame in
            alpha = match.alpha
            if windowNumber == nil { windowNumber = match.number }
            guard windowNumber == match.number else {
                stage = "window_changed"
                return nil
            }
            guard !expired else {
                stage = "timeout"
                return nil
            }
            guard match.alpha == 1 else {
                opaqueFrame = nil
                waiting = true
                stage = "alpha"
                return nil
            }
            guard opaqueFrame == frame else {
                opaqueFrame = frame
                waiting = true
                stage = "frame"
                return nil
            }
            let result = capture(match.window)
            switch result {
            case .success: stage = "success"
            case .failure(let failure):
                stage = failure.stage
                if case .noOpaquePixel = failure { waiting = attempts.isEmpty && now() < deadline }
            }
            attempts.append(["stage": stage, "elapsed_ms": Int((now() - start) * 1000)])
            return result
        }
        if !sample.visible {
            opaqueFrame = nil
            waiting = !expired
            stage = expired ? "timeout" : "visibility"
        }
        diagnostics = sample.diagnostics
        diagnostics["stage"] = stage
        diagnostics["elapsed_ms"] = Int((now() - start) * 1000)
        diagnostics["attempts"] = attempts
        diagnostics["window_number"] = windowNumber
        diagnostics["alpha"] = alpha
        return (sample, waiting)
    }
}
