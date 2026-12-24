import Foundation
import Testing

@MainActor
func waitUntil(in mode: RunLoop.Mode, _ ready: () -> Bool) {
    let deadline = ContinuousClock.now + .seconds(30)
    while !ready() && ContinuousClock.now < deadline {
        _ = RunLoop.main.run(mode: mode, before: Date(timeIntervalSinceNow: 0.01))
    }
}

@MainActor
func waitUntil(interval: Duration = .milliseconds(5), sourceLocation: SourceLocation = #_sourceLocation,
               _ ready: @MainActor () async throws -> Bool) async throws {
    let clock = ContinuousClock()
    let deadline = clock.now + .seconds(30)
    while try await !ready() {
        try #require(clock.now < deadline, "Condition still false after 30 seconds", sourceLocation: sourceLocation)
        try await Task.sleep(for: interval)
    }
}
