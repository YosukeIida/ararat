import Testing
@testable import Ararat

@Test func findPendingRequiresASeparateScreenRun() {
    let flag = "--ararat-find-pending-check"
    #expect(FindPendingCheck.enabled(screen: true, arguments: [flag]))
    #expect(!FindPendingCheck.enabled(screen: false, arguments: [flag]))
    #expect(!FindPendingCheck.enabled(screen: true, arguments: []))
    for scope in ["--ararat-keyboard-main-scope", "--ararat-space-matrix-check"] {
        #expect(!FindPendingCheck.enabled(screen: true, arguments: [scope, flag]))
    }
}

@Test func findPendingAcceptsOnlyTheSameVisibleSpinnerAcrossCapture() {
    typealias Sample = FindPendingCheck.Sample
    let pending = Sample(request: 2, final: false, spinning: true)
    let done = Sample(request: 2, final: true, spinning: false)
    let hidden = Sample(request: 2, final: false, spinning: false)
    let replaced = Sample(request: 3, final: false, spinning: true)
    for after in [pending, done, hidden, replaced] {
        var check = FindPendingCheck(previousRequest: 1, started: 0)
        var state = pending
        _ = check.observe(now: 0.25, sample: { state }, capture: {
            state = after
            return "shot.png"
        })
        let result = check.observe(now: 1, sample: { done }, capture: { nil })
        let accepted = after.request == 2 && after.spinning
        #expect(result?["find_pending_captured"] as? Bool == accepted)
        #expect(result?["find-pending_screenshot"] as? String == (accepted ? "shot.png" : nil))
        #expect(result?["find_pending_elapsed_ms"] as? Double == 1000)
    }
}

@Test func findPendingReportsMissingEvidence() {
    var check = FindPendingCheck(previousRequest: 1, started: 0)
    var attempts = 0
    func tick(_ time: Double, request: Int = 2, final: Bool = false, spinning: Bool = true) -> [String: Any]? {
        check.observe(now: time, sample: { .init(request: request, final: final, spinning: spinning) },
                      capture: { attempts += 1; return nil })
    }
    #expect(tick(0.24) == nil)
    #expect(tick(0.24, final: true)?["find_pending_captured"] as? Bool == false)
    #expect(tick(0.3, request: 1) == nil)
    #expect(tick(0.4, spinning: false) == nil)
    #expect(attempts == 0)
    #expect(tick(0.5) == nil)
    #expect(tick(1) == nil)
    #expect(attempts == 1)
    let timeout = tick(15)
    #expect(timeout?["find_pending_final"] as? Bool == false)
    #expect(timeout?["find_pending_captured"] as? Bool == false)
}
