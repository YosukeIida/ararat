import Foundation
import Testing
@testable import AraratKit
@testable import AraratUI

@Test func pendingResetStopsAutomaticSyncEvenWhenResumingPairing() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.recordFailure(CoreError.Sync(message: "Sync stopped pending reset", kind: .other))
    #expect(!status.canRetryAutomatically)
    status.resumingPairing = true
    #expect(status.canRetry)
    #expect(!status.canRetryAutomatically)
    status.recordFailure(CoreError.Sync(message: "Relay request failed", kind: .temporaryNetwork))
    #expect(status.canRetryAutomatically)
}

@Test func replicaPollDeadlineSurvivesWakeReconnectAndRetry() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    #expect(pace.poll == start)
    pace.polled(at: start)
    for second in [1, 5, 61, 299] {
        let now = start + .seconds(second)
        pace.activity(true, at: now, wake: true)
        pace.reconnected(at: now)
        pace.retry(at: now)
        #expect(pace.poll > now)
        pace.received(at: now, jitter: 0)
    }
    #expect(pace.poll == start + .seconds(300))
}

@Test func replicaWaitUsesOnlyTheRelayDeadline() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.waitForReplica(retryAt: 1030, relayNow: 1000, at: start)
    pace.reconnected(at: start + .seconds(2))
    pace.retry(at: start + .seconds(4))
    #expect(!pace.ready(at: start + .seconds(29)))
    #expect(pace.ready(at: start + .seconds(30)))
    pace.waitForReplica(retryAt: 1000, relayNow: 1030, at: start)
    #expect(pace.retryAfter == start)
}

@Test func syncConnectionFailureWaitsUntilWakeOrActivation() {
    let start = ContinuousClock.now
    let error = "Relay request failed"
    #expect(SyncSettingsPane.statusMessage(error) == "Can’t reach the sync server. Check your internet connection and try syncing again.")
    for active in [true, false] {
        var pace = SyncPace(now: start)
        pace.activity(active, at: start)
        let deadline = pace.failed(error, at: start, jitter: 2)
        #expect(deadline == start + .seconds(active ? 17 : 302))
        pace.activity(true, at: start + .seconds(1))
        #expect(pace.ready(at: start + .seconds(7)) == !active)
        pace.activity(true, at: start + .seconds(8), wake: true)
        #expect(pace.send(.edit, at: start + .seconds(8), flush: true))
        #expect(pace.ready(at: deadline))
    }
}

@Test func syncReceiveFollowsApplicationActivity() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.received(at: start, jitter: 2)
    #expect(pace.receive == start + .seconds(302))
    pace.activity(true, at: start + .seconds(1))
    #expect(pace.receive == start + .seconds(1))
    pace.received(at: start + .seconds(1), jitter: 1)
    #expect(pace.receive == start + .seconds(17))
    pace.activity(true, at: start + .seconds(3))
    #expect(pace.receive == start + .seconds(17))
    pace.activity(false, at: start + .seconds(4))
    #expect(pace.receive == start + .seconds(302))
    pace.activity(false, at: start + .seconds(6), wake: true)
    #expect(pace.receive == start + .seconds(6))
}

@Test func syncEditsAndVisitsHaveSeparateDeadlines() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.received(at: start, jitter: 0)
    #expect(!pace.send(.edit, at: start + .seconds(14)))
    #expect(pace.send(.edit, at: start + .seconds(15)))
    #expect(!pace.send(.visits, at: start + .seconds(59)))
    #expect(pace.send(.visits, at: start + .seconds(60)))
    #expect(pace.send(.visits, at: start + .seconds(4), flush: true))
    pace.sentVisits(at: start + .seconds(60))
    #expect(!pace.send(.visits, at: start + .seconds(119)))
    #expect(pace.send(.visits, at: start + .seconds(120)))
    pace.writesAfter = start + .seconds(300)
    #expect(!pace.send(.visits, at: start + .seconds(5), flush: true))
    #expect(!pace.send(.edit, at: start + .seconds(15)))
    pace.retryAfter = start + .seconds(137)
    pace.activity(true, at: start + .seconds(20), wake: true)
    #expect(!pace.ready(at: start + .seconds(136)))
    #expect(pace.ready(at: start + .seconds(137)))
    #expect(!pace.send(.edit, at: start + .seconds(137), flush: true))
    #expect(pace.send(.edit, at: start + .seconds(300)))
}

@Test func dailyLimitUsesLocalResetTime() {
    let reset = Date(timeIntervalSince1970: 86400)
    func message(_ hours: Int, _ offset: Int, _ locale: String, known: Bool = true) -> String {
        SyncDailyLimit(reset: known ? 86400 : nil).message(now: reset.addingTimeInterval(Double(-hours * 3600)),
            zone: TimeZone(secondsFromGMT: offset * 3600)!, locale: Locale(identifier: locale))
    }
    let prefix = "Today’s sync limit is reached. Edits stay on this Mac and are sent "
    #expect(message(1, 9, "en_US").replacingOccurrences(of: "\u{202F}", with: " ") == prefix + "after 9:00 AM.")
    #expect(message(10, 9, "en_US").replacingOccurrences(of: "\u{202F}", with: " ") == prefix + "after 9:00 AM tomorrow.")
    #expect(message(1, 9, "en_US", known: false) == prefix + "later.")
    #expect(message(1, -8, "en_GB") == prefix + "after 16:00.")
}

@Test func dailyLimitTakesPrecedenceOverStalledSending() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 1, sealed: 0,
                                 oversized: 0, blocked: 0, dependent: 0, examples: [], first: 7, paused: false)
    let start = ContinuousClock.now
    for seconds in [0, 15, 30] {
        status.recordAttempt(first: 7, now: start + .seconds(seconds))
    }
    #expect(status.connectionStatus == "Sending stopped")
    status.dailyLimit = SyncDailyLimit(reset: UInt64(Date().timeIntervalSince1970) + 3600)
    #expect(status.connectionStatus == "Waiting to send")
}

@Test func syncWakeFailureAllowsForegroundAndManualRetry() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.activity(false, at: start, wake: true)
    _ = pace.failed("Relay request failed", at: start, jitter: 0)
    #expect(pace.retryAfter <= start + .seconds(1))
    pace.activity(true, at: start + .seconds(2))
    #expect(pace.ready(at: start + .seconds(2)))
    #expect(pace.send(.edit, at: start + .seconds(2)))
    var attempts = 0
    for n in 1...20 {
        let now = start + .seconds(2) + .milliseconds(n * 100)
        _ = pace.failed("Relay request failed", at: now, jitter: 0)
        pace.activity(false, at: now)
        pace.activity(true, at: now)
        if pace.ready(at: now) { attempts += 1 }
    }
    #expect(attempts == 0)
    #expect(!pace.ready(at: start + .milliseconds(6999)))
    #expect(pace.send(.edit, at: start + .seconds(7)))
}

@Test func syncDailyLimitExpiresOfflineAndDoesNotMaskRefusal() {
    var status = WorkspaceSyncStatus()
    status.dailyLimit = SyncDailyLimit(reset: 86400)
    #expect(status.dailyLimitMessage == nil)
    status.dailyLimit = SyncDailyLimit(reset: nil)
    for code in [401, 403] {
        status.error = "Relay returned HTTP \(code)"
        #expect(status.connectionStatus == "Sending stopped")
    }
}

@Test func retryAndNetworkChangesRespectRelayWaits() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.activity(true, at: start)
    _ = pace.failed("Relay request failed", at: start, jitter: 0)
    pace.retry(at: start + .seconds(1))
    #expect(pace.ready(at: start + .seconds(1)))
    _ = pace.failed("Relay request failed", at: start, jitter: 0)
    pace.reconnected(at: start + .seconds(2))
    #expect(pace.ready(at: start + .seconds(2)))
    #expect(pace.send(.edit, at: start + .seconds(2)))
    for n in 1...20 {
        let now = start + .seconds(2) + .milliseconds(n * 100)
        pace.reconnected(at: now)
        #expect(!pace.ready(at: now))
    }
    #expect(pace.ready(at: start + .seconds(7)))
    for error in ["Sync is busy. Retry in 137 seconds.", "Waiting for the exclusive sync lease. It expires in 137 seconds unless renewed."] {
        let deadline = pace.failed(error, at: start, jitter: 2)
        #expect(deadline == start + .seconds(139))
        pace.activity(true, at: start + .seconds(5), wake: true)
        pace.reconnected(at: start + .seconds(6))
        pace.retry(at: start + .seconds(7))
        #expect(!pace.ready(at: start + .seconds(138)))
        #expect(pace.ready(at: deadline))
    }
    pace.writesAfter = start + .seconds(300)
    pace.retry(at: start + .seconds(200))
    #expect(!pace.send(.edit, at: start + .seconds(200), flush: true))
    #expect(pace.send(.edit, at: start + .seconds(300)))
}

@Test func leaseWaitDoesNotCountAsStopped() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 1, sealed: 0,
                                 oversized: 0, blocked: 0, dependent: 0, examples: [], first: 7, paused: false)
    let start = ContinuousClock.now
    for second in [0, 15, 30] { status.recordAttempt(first: 7, now: start + .seconds(second)) }
    status.retryAt = Date().addingTimeInterval(300)
    #expect(status.connectionStatus == "Waiting to send")
    status.dailyLimit = SyncDailyLimit(reset: nil)
    let expired = status.expireWait(at: Date().addingTimeInterval(301))
    #expect(expired)
    #expect(status.dailyLimitMessage == nil)
}

@Test func retryLeasePreservesRateLimit() {
    let start = ContinuousClock.now
    var status = WorkspaceSyncStatus()
    status.active = true
    status.waitingForLease = true
    #expect(!status.canRetry)
    var pace = SyncPace(now: start)
    pace.writesAfter = start + .seconds(1800)
    pace.retryAfter = start + .seconds(60)
    pace.retryLease(at: start + .seconds(1))
    #expect(!pace.send(.edit, at: start + .seconds(59)))
    #expect(pace.send(.edit, at: start + .seconds(60)))
    #expect(pace.send(.visits, at: start + .seconds(60)))
}

@Test func capacityWarningsUseTheFullestCounterAndSurviveRestart() throws {
    let suite = UUID().uuidString
    let defaults = try #require(UserDefaults(suiteName: suite))
    let key = "capacity"
    defer { defaults.removeObject(forKey: key) }
    for (index, limit) in [100_000, 224 * 1024 * 1024, 13 * 1024 * 1024 - 256 * 1024, 748_014_080].enumerated() {
        for threshold in [75, 90] {
            let boundary = (limit * threshold + 99) / 100
            for offset in -1...1 {
                defaults.removeObject(forKey: key)
                var values = [UInt64](repeating: 0, count: 4)
                values[index] = UInt64(boundary + offset)
                let sample = SyncCapacity(seconds: 1, logs: values[0], bytes: values[1], metadata: values[2], available: 748_014_080 - values[3])
                let message = sample.message(key: key, defaults: defaults)
                let percent = offset < 0 ? threshold - 1 : threshold
                if percent < 75 {
                    #expect(message == nil)
                } else {
                    #expect(message?.contains("\(percent)%") == true)
                    #expect(message?.contains("Edits stay on this Mac") == true)
                    #expect(message?.contains("estimate") == true)
                    #expect(message?.contains("almost full") == (percent >= 90))
                }
            }
        }
    }
    defaults.removeObject(forKey: key)
    let first = SyncCapacity(seconds: 1, logs: 74_000, bytes: 0, metadata: 0, available: 748_014_080)
    #expect(first.message(key: key, defaults: defaults) == nil)
    let next = SyncCapacity(seconds: 86401, logs: 75_000, bytes: 0, metadata: 0, available: 748_014_080)
    let restarted = try #require(UserDefaults(suiteName: suite))
    #expect(next.message(key: key, defaults: restarted)?.contains("25 days") == true)
    let spike = SyncCapacity(seconds: 86401, logs: 75_000, bytes: 0, metadata: 0, available: 1)
    #expect(spike.message(key: key, defaults: restarted)?.contains("25 days") == true)
    let flat = SyncCapacity(seconds: 172801, logs: 75_000, bytes: 0, metadata: 0, available: 1)
    let warning = try #require(flat.message(key: key, defaults: restarted))
    #expect(!warning.contains("day") && !warning.contains("estimate"))
    let full = SyncCapacity(seconds: 86402, logs: 100_000, bytes: 0, metadata: 0, available: 748_014_080)
    #expect(full.message(key: key, defaults: defaults)?.contains("full") == true)
}

@Test func refusedAppendSurvivesRestartUntilAcceptanceOrReplacement() throws {
    var saved = WorkspaceSync.SavedGroup(credentials: Data(), backup: "", creator: true)
    var status = WorkspaceSyncStatus()
    status.capacityWarning = "Sync storage is almost full (99% used)."
    saved.storageFull = true
    let data = try JSONEncoder().encode(saved)
    let restored = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: data)
    status.storageFull = restored.storageFull == true
    #expect(status.capacityMessage == "Sync storage is full, so syncing has stopped. Edits stay on this Mac.")
    #expect(status.connectionStatus == "Sending stopped")
    status.storageFull = false
    #expect(status.capacityMessage == nil)
    let replacement = WorkspaceSync.SavedGroup(credentials: Data(), backup: "", creator: false)
    #expect(replacement.storageFull == nil)
}

@Test func leaseWaitCapsTheJitterWithoutShorteningOtherDelays() {
    #expect(SyncPace.writeDelay(1800, lease: true, jitter: 3) == 60)
    #expect(SyncPace.writeDelay(59, lease: true, jitter: 2) == 60)
    #expect(SyncPace.writeDelay(10, lease: true, jitter: 2) == 12)
    #expect(SyncPace.writeDelay(300, lease: false, jitter: 2) == 302)
}

@Test func reconnectRetriesEditsWithoutExtendingTheWindow() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.activity(true, at: start)
    let error = "Relay request failed"
    for _ in 1...6 {
        _ = pace.failed(error, at: start, jitter: 0)
    }
    pace.reconnected(at: start)
    #expect(pace.failures == 0)
    for second in stride(from: 0, to: 10, by: 2) {
        let now = start + .seconds(second)
        #expect(pace.send(.edit, at: now))
        pace.checked(at: now)
        let deadline = pace.failed(error, at: now, jitter: 3)
        #expect(deadline == now + .seconds(2))
        pace.reconnected(at: now + .seconds(1))
        #expect(!pace.ready(at: now + .seconds(1)))
    }
    let end = start + .seconds(10)
    let deadline = pace.failed(error, at: end, jitter: 1)
    #expect(deadline == end + .seconds(16))
    #expect(pace.failures == 1)
    pace.reconnected(at: start + .seconds(60))
    #expect(pace.ready(at: start + .seconds(60)))
    #expect(pace.failures == 0)
}

@Test func reconnectHonorsRateAndWriteLimits() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.activity(true, at: start)
    pace.writesAfter = start + .seconds(300)
    pace.reconnected(at: start)
    let deadline = pace.failed("Relay returned HTTP 429", at: start, jitter: 2)
    pace.reconnected(at: start + .seconds(60))
    #expect(deadline == start + .seconds(62))
    #expect(!pace.ready(at: start + .seconds(61)))
    #expect(pace.ready(at: deadline))
    #expect(!pace.send(.edit, at: deadline))
    #expect(pace.send(.edit, at: start + .seconds(300)))
}

@Test func reconnectStopsFastRetriesWhenTheAppBecomesInactive() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.activity(true, at: start)
    pace.reconnected(at: start)
    let now = start + .seconds(1)
    pace.activity(false, at: now)
    #expect(pace.failed("Relay request failed", at: now, jitter: 0) == now + .seconds(300))
}

@Test func receivingEndsFastRetriesAndRestartsBackoff() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.activity(true, at: start)
    pace.reconnected(at: start)
    _ = pace.failed("Relay returned HTTP 503", at: start, jitter: 0)
    let now = start + .seconds(6)
    pace.received(at: now, jitter: 0)
    #expect(pace.failed("Relay returned HTTP 503", at: now, jitter: 0) == now + .seconds(6))
    #expect(pace.failed("Relay request failed", at: now, jitter: 0) == now + .seconds(15))
}

@Test func historyLimitShowsLocalResumeTimeWithoutDelayingWrites() {
    var status = WorkspaceSyncStatus()
    let reset = Date(timeIntervalSince1970: 1_999_987_200)
    status.historyResume = reset
    #expect(status.historyMessage(at: reset.addingTimeInterval(-1))?.contains(
        reset.formatted(date: .abbreviated, time: .shortened)) == true)
    #expect(status.historyMessage(at: reset) == nil)
    #expect(status.retryAt == nil && status.dailyLimit == nil)
}

@Test func replicaFailuresBackOffAndRespectRecovery() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    _ = pace.connectionFailed(at: start, jitter: 1)
    #expect(!pace.ready(at: start + .seconds(300)))
    #expect(pace.ready(at: start + .seconds(301)))
    pace.activity(true, at: start + .seconds(1))
    var now = start + .seconds(1)
    for seconds in [15, 24, 48, 96, 192, 192] {
        #expect(pace.ready(at: now))
        _ = pace.connectionFailed(at: now, jitter: 0)
        now += .seconds(seconds)
        #expect(!pace.ready(at: now - .seconds(1)))
    }
    pace.reconnected(at: now)
    #expect(pace.ready(at: now))
    _ = pace.connectionFailed(at: now, jitter: 3)
    #expect(!pace.ready(at: now + .seconds(1)))
    #expect(pace.ready(at: now + .seconds(2)))
}
