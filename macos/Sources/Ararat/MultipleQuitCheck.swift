struct MultipleQuitCheck {
    private(set) var restorations: [Int] = []
    private(set) var lostWindow = false

    private var currentPhase = 0
    private var missingTicks = 0

    mutating func restored(in phase: Int) {
        restorations.append(phase)
        missingTicks = 0
    }

    mutating func checkWindows(phase: Int, rootPresent: Bool, childPresent: Bool) -> Bool {
        guard phase == 18 || phase == 19 else { return false }
        if phase != currentPhase {
            currentPhase = phase
            missingTicks = 0
        }
        let restored = restorations.last == phase
        if rootPresent && childPresent {
            missingTicks = 0
            return restored && !lostWindow
        }
        missingTicks += 1
        if missingTicks >= (restored ? 3 : 20) { lostWindow = true }
        return false
    }

    func accepts(_ events: [Bool]) -> Bool {
        guard !lostWindow, restorations == [18, 19] else { return false }
        var transitions: [Bool] = []
        for closing in events where closing || transitions.last != false {
            transitions.append(closing)
        }
        return transitions == [true, false, true, false, true]
    }
}
