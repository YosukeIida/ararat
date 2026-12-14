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
                 findWindow: (NSRect) -> Window?, capture: (Window) -> Result<String, ScreenCaptureFailure>) {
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
        guard let window else { return }
        switch capture(window) {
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
            "screenshot_ok": windowMatched == true ? (screenshot != nil) as Any : NSNull(),
            "screenshot": screenshot as Any? ?? NSNull()
        ]
        if let failure {
            result["screenshot_failure"] = failure.stage
            if case .exit(let status) = failure { result["screenshot_exit_status"] = status }
        }
        return result
    }
}
