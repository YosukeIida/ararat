import os

struct ScreenCheckProgress: Sendable {
    private let state: OSAllocatedUnfairLock<(phase: Int, attempts: Int, step: String)>

    init(_ initialStep: String) {
        state = OSAllocatedUnfairLock(initialState: (0, 0, initialStep))
    }

    func record(phase: Int, attempts: Int, step: String? = nil) {
        state.withLock {
            $0.phase = phase
            $0.attempts = attempts
            if let step { $0.step = step }
        }
    }

    func failure(_ error: String? = nil) -> [String: Any] {
        let last = state.withLock { $0 }
        return ["phase": last.phase, "attempts": last.attempts, "step": last.step, "error": error ?? last.step]
    }
}
