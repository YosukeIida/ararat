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
        let final: Bool
        let spinning: Bool
    }

    let previousRequest: Int
    let started: TimeInterval
    var screenshot: String?
    var attempted = false

    mutating func observe(now: TimeInterval, sample: () -> Sample, capture: () -> String?) -> [String: Any]? {
        let elapsed = now - started
        let before = sample()
        let current = before.request > previousRequest
        let finished = current && before.final
        if !finished && elapsed < 15 {
            if current && elapsed >= 0.25 && before.spinning && !attempted {
                attempted = true
                if let path = capture() {
                    let after = sample()
                    if after.request == before.request && !after.final && after.spinning {
                        screenshot = path
                    }
                }
            }
            return nil
        }
        var result: [String: Any] = [
            "case": "find-pending", "find_pending_elapsed_ms": elapsed * 1000,
            "find_pending_final": finished, "find_pending_captured": screenshot != nil
        ]
        result["find-pending_screenshot"] = screenshot
        return result
    }
}
