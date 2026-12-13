import Foundation

struct FindPendingCheck {
    static let flag = "--ararat-find-pending-check"
    static let query = "ararat-pending"

    static func enabled(screen: Bool, arguments: [String]) -> Bool {
        screen && arguments.contains(flag) && !arguments.contains("--ararat-keyboard-main-scope")
            && !arguments.contains("--ararat-space-matrix-check")
    }

    struct Sample {
        let request: Int
        let textMatched: Bool
        let final: Bool
        let matches: Int
        let spinning: Bool

        func values(at milliseconds: Double) -> [String: Any] {
            ["elapsed_ms": milliseconds, "request": request, "text_matched": textMatched,
             "raw_final": final, "matches": matches, "spinner_visible": spinning]
        }
    }

    let previousRequest: Int
    let started: TimeInterval
    var screenshot: String?
    var attempted = false
    var first: [String: Any]?
    var firstNewRequestMS: Double?
    var firstCurrentMS: Double?
    var firstSpinnerMS: Double?

    mutating func observe(now: TimeInterval, sample: () -> Sample, capture: () -> String?) -> [String: Any]? {
        let elapsed = now - started
        let before = sample()
        let milliseconds = elapsed * 1000
        let newRequest = before.request > previousRequest
        let current = newRequest && before.textMatched
        if first == nil { first = before.values(at: milliseconds) }
        if newRequest && firstNewRequestMS == nil { firstNewRequestMS = milliseconds }
        if current && firstCurrentMS == nil { firstCurrentMS = milliseconds }
        if before.spinning && firstSpinnerMS == nil { firstSpinnerMS = milliseconds }
        let finished = current && before.final
        if !finished && elapsed < 15 {
            if current && elapsed >= 0.25 && before.spinning && !attempted {
                attempted = true
                if let path = capture() {
                    let after = sample()
                    if after.textMatched && after.request == before.request && !after.final && after.spinning {
                        screenshot = path
                    }
                }
            }
            return nil
        }
        var result: [String: Any] = [
            "case": "find-pending", "find_pending_elapsed_ms": milliseconds,
            "find_pending_request_before": previousRequest,
            "find_pending_last": before.values(at: milliseconds),
            "find_pending_capture_attempted": attempted,
            "find_pending_final": finished, "find_pending_captured": screenshot != nil
        ]
        result["find_pending_first"] = first
        result["find_pending_first_new_request_ms"] = firstNewRequestMS
        result["find_pending_first_current_ms"] = firstCurrentMS
        result["find_pending_first_spinner_ms"] = firstSpinnerMS
        result["find-pending_screenshot"] = screenshot
        return result
    }
}
