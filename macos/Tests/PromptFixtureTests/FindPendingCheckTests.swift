import Testing
@testable import Ararat

private let target = (live: "tab", profile: "Default")

@Test func findPendingRequiresASeparateScreenRun() {
    let flag = "--ararat-find-pending-check"
    #expect(FindPendingCheck.enabled(screen: true, arguments: [flag]))
    #expect(!FindPendingCheck.enabled(screen: false, arguments: [flag]))
    #expect(!FindPendingCheck.enabled(screen: true, arguments: []))
    for scope in ["--ararat-keyboard-main-scope", "--ararat-space-matrix-check"] {
        #expect(!FindPendingCheck.enabled(screen: true, arguments: [scope, flag]))
    }
}

@Test func findPendingAcceptsOnlyTheCurrentResultAndVisibleSpinnerAcrossCapture() {
    typealias Sample = FindPendingCheck.Sample
    let pending = Sample(target: target, request: 2, textMatched: true, final: false, matches: 3, spinning: true)
    let done = Sample(target: target, request: 2, textMatched: true, final: true, matches: 3, spinning: false)
    let hidden = Sample(target: target, request: 2, textMatched: true, final: false, matches: 3, spinning: false)
    let empty = Sample(target: target, request: 2, textMatched: true, final: false, matches: 0, spinning: true)
    let otherTab = Sample(target: ("other", "Default"), request: 2, textMatched: true, final: false, matches: 3, spinning: true)
    let otherProfile = Sample(target: ("tab", "other"), request: 2, textMatched: true, final: false, matches: 3, spinning: true)
    let replaced = Sample(target: target, request: 3, textMatched: true, final: false, matches: 3, spinning: true)
    let wrong = Sample(target: target, request: 2, textMatched: false, final: false, matches: 3, spinning: true)
    let finalVisible = Sample(target: target, request: 2, textMatched: true, final: true, matches: 1, spinning: true)
    for (after, accepted) in [(pending, true), (done, false), (hidden, false), (replaced, true),
                              (otherTab, false), (otherProfile, false), (empty, false), (wrong, false), (finalVisible, false)] {
        var check = FindPendingCheck(target: target, previousRequest: 1, started: 0)
        var state = pending
        _ = check.observe(now: 0.25, sample: { state }, capture: {
            state = after
            return "shot.png"
        })
        let result = check.observe(now: 1, sample: { done }, capture: { nil })
        #expect(result?["find_pending_capture_attempted"] as? Bool == true)
        #expect(result?["find_pending_captured"] as? Bool == accepted)
        #expect(result?["find-pending_screenshot"] as? String == (accepted ? "shot.png" : nil))
        #expect(result?["find_pending_elapsed_ms"] as? Double == 1000)
    }
}

@Test func findPendingReportsMissingEvidence() {
    var check = FindPendingCheck(target: target, previousRequest: 1, started: 0)
    var attempts = 0
    func tick(_ time: Double, matches: Int = 3, final: Bool = false, spinning: Bool = true) -> [String: Any]? {
        check.observe(now: time, sample: { .init(target: target, request: 2, textMatched: true, final: final, matches: matches, spinning: spinning) },
                      capture: { attempts += 1; return nil })
    }
    #expect(tick(0.24) == nil)
    #expect(tick(0.24, final: true)?["find_pending_captured"] as? Bool == false)
    check = FindPendingCheck(target: target, previousRequest: 1, started: 0)
    #expect(tick(0.3, matches: 0) == nil)
    #expect(tick(0.4, spinning: false) == nil)
    #expect(attempts == 0)
    #expect(tick(0.5) == nil)
    #expect(tick(1) == nil)
    #expect(attempts == 1)
    let timeout = tick(15)
    #expect(timeout?["find_pending_final"] as? Bool == false)
    #expect(timeout?["find_pending_first_current_ms"] as? Double == 400)
    #expect(timeout?["find_pending_capture_attempted"] as? Bool == true)
    #expect(timeout?["find_pending_captured"] as? Bool == false)
}

@Test func findPendingRejectsEmptyAndMismatchedFinalUpdates() {
    for (request, matched) in [(7, true), (8, false)] {
        var check = FindPendingCheck(target: target, previousRequest: 7, started: 0)
        let state = FindPendingCheck.Sample(target: target, request: request, textMatched: matched, final: true, matches: matched ? 0 : 9, spinning: true)
        #expect(check.observe(now: 1, sample: { state }, capture: { "shot.png" }) == nil)
        let result = check.observe(now: 15, sample: { state }, capture: { nil })
        let last = result?["find_pending_last"] as? [String: Any]
        #expect(result?["find_pending_request_before"] as? Int == 7)
        #expect(last?["request"] as? Int == request)
        #expect(last?["text_matched"] as? Bool == matched)
        #expect(last?["raw_final"] as? Bool == true)
        #expect(last?["matches"] as? Int == (matched ? 0 : 9))
        #expect(result?["find_pending_first_new_request_ms"] as? Double == (matched ? nil : 1000))
        #expect(result?["find_pending_first_current_ms"] == nil)
        #expect(result?["find_pending_final"] as? Bool == false)
        #expect(result?["find_pending_capture_attempted"] as? Bool == false)
    }
}

@Test func findPendingKeepsFirstPollThroughLateCompletion() {
    var check = FindPendingCheck(target: target, previousRequest: 4, started: 10)
    func tick(_ now: Double, matched: Bool, final: Bool) -> [String: Any]? {
        check.observe(now: now, sample: {
            .init(target: target, request: 5, textMatched: matched, final: final, matches: final ? 200000 : 3, spinning: !final)
        }, capture: { "shot.png" })
    }
    #expect(tick(10.5, matched: false, final: false) == nil)
    #expect(tick(11, matched: true, final: false) == nil)
    let result = tick(24.875, matched: true, final: true)
    let first = result?["find_pending_first"] as? [String: Any]
    let last = result?["find_pending_last"] as? [String: Any]
    #expect(first?["elapsed_ms"] as? Double == 500)
    #expect(first?["request"] as? Int == 5)
    #expect(first?["text_matched"] as? Bool == false)
    #expect(first?["raw_final"] as? Bool == false)
    #expect(first?["spinner_visible"] as? Bool == true)
    #expect(first?["matches"] as? Int == 3)
    #expect(result?["find_pending_first_current_ms"] as? Double == 1000)
    #expect(result?["find_pending_first_spinner_ms"] as? Double == 500)
    #expect(last?["elapsed_ms"] as? Double == 14875)
    #expect(last?["spinner_visible"] as? Bool == false)
    #expect(last?["matches"] as? Int == 200000)
    #expect(result?["find_pending_final"] as? Bool == true)
}

@Test func findPendingRecognizesRequestZeroWithoutAnIDChange() {
    var check = FindPendingCheck(target: target, previousRequest: 0, started: 0)
    let result = check.observe(now: 0.125, sample: {
        .init(target: target, request: 0, textMatched: true, final: true, matches: 200000, spinning: false)
    }, capture: { nil })
    #expect(result?["find_pending_first_new_request_ms"] == nil)
    #expect(result?["find_pending_first_current_ms"] as? Double == 125)
    #expect(result?["find_pending_final"] as? Bool == true)
    #expect(result?["find_pending_captured"] as? Bool == false)
}
