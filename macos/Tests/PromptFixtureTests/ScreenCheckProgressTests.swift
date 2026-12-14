import Testing
@testable import Ararat

@Test func screenCheckProgressKeepsLastConditionBetweenTicks() {
    let progress = ScreenCheckProgress("waiting for first tick")
    #expect(progress.failure()["attempts"] as? Int == 0)
    progress.record(phase: 1, attempts: 3, step: "seed selected")
    progress.record(phase: 1, attempts: 4)
    let timeout = progress.failure()
    #expect(timeout["phase"] as? Int == 1)
    #expect(timeout["attempts"] as? Int == 4)
    #expect(timeout["error"] as? String == "seed selected")
    let failure = progress.failure("engine exited")
    #expect(failure["step"] as? String == "seed selected")
    #expect(failure["error"] as? String == "engine exited")
}
