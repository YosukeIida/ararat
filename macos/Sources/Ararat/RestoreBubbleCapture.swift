import Foundation

struct RestoreBubbleCapture {
    let visible: Bool
    private let state: [String: Any]
    private var frame: NSRect?
    private var widthOK: Bool?
    private var heightOK: Bool?
    private var anchorOK: Bool?
    private var windowMatched: Bool?
    private var screenshotOK: Bool?
    private(set) var screenshot: String?

    init<Window>(state: [String: Any], nearAnchor: (NSRect) -> Bool,
                 findWindow: (NSRect) -> Window?, capture: (Window) -> String?) {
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
        screenshot = capture(window)
        screenshotOK = screenshot != nil
    }

    var diagnostics: [String: Any] {
        [
            "state": state,
            "visible": visible,
            "width": frame?.width as Any? ?? NSNull(),
            "height": frame?.height as Any? ?? NSNull(),
            "width_ok": widthOK as Any? ?? NSNull(),
            "height_ok": heightOK as Any? ?? NSNull(),
            "anchor_ok": anchorOK as Any? ?? NSNull(),
            "window_matched": windowMatched as Any? ?? NSNull(),
            "screenshot_ok": screenshotOK as Any? ?? NSNull(),
            "screenshot": screenshot as Any? ?? NSNull()
        ]
    }
}
