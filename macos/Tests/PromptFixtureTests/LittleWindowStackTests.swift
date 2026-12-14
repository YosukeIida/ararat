import Foundation
import Testing
@testable import Ararat

private func sample(_ time: TimeInterval, _ numbers: [Int] = [676, 674, 667],
                    active: Bool = true, key: Bool = true) -> LittleWindowCheckState.StackSample {
    .init(numbers: numbers, editor: numbers.firstIndex(of: 667), existing: 674, new: 676,
          active: active, key: key, uptime: time)
}

@MainActor @Test func externalStackMatchesOnOneTickWithinEachDeadline() {
    let check = LittleWindowCheckState()
    let click = "external_after_click"
    #expect(check.observeStack(sample(1, key: false), stage: click) == nil)
    #expect(check.observeStack(sample(10, [674, 667]), stage: click) == nil)
    #expect(check.observeStack(sample(11, active: false), stage: click) == nil)
    #expect(check.observeStack(sample(11.5, key: false), stage: click) == nil)
    #expect(check.observeStack(sample(12), stage: click) == true)
    let result = check.details[click] as? [String: Any]
    let first = result?["first"] as? [String: Any]
    #expect(first?["front_to_back"] as? [Int] == [674, 667])
    #expect(result?["front_to_back"] as? [Int] == [676, 674, 667])
    #expect(result?["matched_uptime"] as? Double == 12)
    #expect(result?["elapsed"] as? Double == 2)
    #expect(result?["other_windows"] == nil)
    #expect(check.observeStack(sample(20), stage: "external_after_key") == true)
    #expect(JSONSerialization.isValidJSONObject(check.details))
}

@MainActor @Test func externalStackRejectsLateMatchAndTimesOutWithoutKey() {
    let stage = "external_after_key"
    for last in [sample(12.01), sample(12, key: false), sample(12, active: false),
                 sample(12, [676, 667, 674]), sample(12, [676, 674]), sample(12, [676, 667])] {
        let check = LittleWindowCheckState()
        #expect(check.observeStack(sample(10, [674, 676, 667]), stage: stage) == nil)
        #expect(check.observeStack(sample(11, key: false), stage: stage) == nil)
        let screen = TimeoutScreen()
        #expect(CheckWindowWait.resultContext(screen: screen)["timeout_screen"] == nil)
        let matched = check.observeStack(last, stage: stage) {
            let context = CheckWindowWait.timeoutContext(bundleID: nil, windows: [], ownPID: 1)
            return context.merging(screen.capture(allowed: { true }) { _, _ in .success("/tmp/test.png") }) { _, new in new }
        }
        #expect(matched == false)
        let result = check.details[stage] as? [String: Any]
        #expect(result?["timeout_screen"] as? String == "/tmp/test.png")
        let final = check.diagnostics(screen: false).merging(CheckWindowWait.resultContext(screen: screen)) { old, _ in old }
        #expect(final["timeout_screen"] as? String == "/tmp/test.png")
        #expect(result?["timed_out"] as? Bool == true)
        #expect(result?["frontmost_bundle_id"] != nil)
        #expect(result?["other_windows"] != nil)
        #expect(JSONSerialization.isValidJSONObject(check.details))
        #expect(result?["matched_uptime"] == nil)
        #expect(result?["key"] as? Bool == last.key)
    }
}
