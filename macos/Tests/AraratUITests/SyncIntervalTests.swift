import Foundation
import Testing
@testable import AraratKit
@testable import AraratUI

@Test func syncConnectionFailureWaitsUntilWakeOrActivation() {
    let start = ContinuousClock.now
    let error = "Relay request failed"
    #expect(SyncSettingsPane.statusMessage(error) == "Can’t reach the sync server. Check your internet connection and try syncing again.")
    for active in [true, false] {
        var pace = SyncPace(now: start)
        pace.activity(active, at: start)
        let deadline = pace.failed(error, failures: 1, at: start, jitter: 2)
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
    _ = pace.failed("Relay request failed", failures: 1, at: start, jitter: 0)
    #expect(pace.retryAfter <= start + .seconds(1))
    pace.activity(true, at: start + .seconds(2))
    #expect(pace.ready(at: start + .seconds(2)))
    #expect(pace.send(.edit, at: start + .seconds(2)))
    var attempts = 0
    for n in 1...20 {
        let now = start + .seconds(2) + .milliseconds(n * 100)
        _ = pace.failed("Relay request failed", failures: 2, at: now, jitter: 0)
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
    _ = pace.failed("Relay request failed", failures: 1, at: start, jitter: 0)
    pace.retry(at: start + .seconds(1))
    #expect(pace.ready(at: start + .seconds(1)))
    _ = pace.failed("Relay request failed", failures: 2, at: start, jitter: 0)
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
        let deadline = pace.failed(error, failures: 1, at: start, jitter: 2)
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
    #expect(status.canRetry)
    var pace = SyncPace(now: start)
    pace.writesAfter = start + .seconds(1800)
    pace.retryAfter = start + .seconds(60)
    pace.retryLease(at: start + .seconds(1))
    #expect(!pace.send(.edit, at: start + .seconds(59)))
    #expect(pace.send(.edit, at: start + .seconds(60)))
    #expect(pace.send(.visits, at: start + .seconds(60)))
}
