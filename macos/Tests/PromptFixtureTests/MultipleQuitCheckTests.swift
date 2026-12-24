import Testing
@testable import Ararat

@Test func multipleQuitRequiresOneRestorationPerStay() {
    for phases in [[18], [18, 18], [19, 18], [18, 19, 19], [18, 19, 20]] {
        var check = MultipleQuitCheck()
        for phase in phases { check.restored(in: phase) }
        #expect(!check.accepts([true, false, true, false, false, true]))
    }
    var check = MultipleQuitCheck()
    check.restored(in: 18)
    check.restored(in: 19)
    #expect(check.accepts([true, false, false, true, false, false, true]))
    #expect(!check.accepts([true, true, false, true, false, true]))
    #expect(!check.accepts([true, false, true, true]))
    #expect(!check.accepts([true, false, true, false, true, true]))
}

@Test func multipleQuitWaitsForRestorationAndBothWindows() {
    var check = MultipleQuitCheck()
    for phase in [18, 19] {
        let early = check.checkWindows(phase: phase, rootPresent: true, childPresent: true)
        #expect(!early)
        for _ in 0..<19 {
            let missing = check.checkWindows(phase: phase, rootPresent: false, childPresent: true)
            #expect(!missing)
        }
        check.restored(in: phase)
        let recovering = check.checkWindows(phase: phase, rootPresent: true, childPresent: false)
        #expect(!recovering)
        let ready = check.checkWindows(phase: phase, rootPresent: true, childPresent: true)
        #expect(ready)
        #expect(!check.lostWindow)
    }
    #expect(check.accepts([true, false, true, false, true]))
}

@Test func multipleQuitLosesEitherWindowOnlyDuringStay() {
    for phase in [18, 19] {
        for rootPresent in [true, false] {
            for restored in [true, false] {
                var check = MultipleQuitCheck()
                if restored {
                    check.restored(in: phase)
                    let initial = check.checkWindows(phase: phase, rootPresent: true, childPresent: true)
                    #expect(initial)
                }
                let limit = restored ? 3 : 20
                for tick in 1...limit {
                    let advance = check.checkWindows(phase: phase, rootPresent: rootPresent, childPresent: !rootPresent)
                    #expect(!advance)
                    #expect(check.lostWindow == (tick == limit))
                }
            }
        }
    }
    var check = MultipleQuitCheck()
    for _ in 0..<20 {
        _ = check.checkWindows(phase: 20, rootPresent: false, childPresent: false)
    }
    #expect(!check.lostWindow)
}
