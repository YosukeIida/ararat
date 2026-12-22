import Foundation
import Testing
@testable import AraratKit
@testable import AraratUI

@Test func pendingResetStopsAutomaticSyncEvenWhenResumingPairing() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.recordFailure(CoreError.Sync(message: "Sync stopped pending reset", kind: .reviewRequired))
    #expect(!status.canRetryAutomatically)
    status.resumingPairing = true
    #expect(!status.canRetry)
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

@Test func replicaWaitDoesNotBlockReceiving() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    pace.activity(true, at: start)
    pace.received(at: start, jitter: 0)
    pace.waitForReplica(retryAt: 1030, relayNow: 1000, at: start)
    #expect(pace.receive == start + .seconds(15))
    #expect(pace.ready(at: start + .seconds(15)))
    #expect(!pace.send(.edit, at: start + .seconds(29)))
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
    #expect(pace.receive == start + .seconds(15))
    pace.received(at: start + .seconds(1), jitter: 1)
    #expect(pace.receive == start + .seconds(17))
    pace.activity(true, at: start + .seconds(3))
    #expect(pace.receive == start + .seconds(17))
    pace.activity(false, at: start + .seconds(4))
    #expect(pace.receive == start + .seconds(302))
    pace.activity(true, at: start + .seconds(16))
    #expect(pace.receive == start + .seconds(16))
    pace.activity(false, at: start + .seconds(19), wake: true)
    #expect(pace.receive == start + .seconds(19))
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
    status.sendLimit = .validation
    #expect(status.dailyLimitMessage == nil)
    status.sendLimit = nil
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

@Test func sendLimitsWithoutResumeTime() {
    let limit = SyncDailyLimit(reset: nil)
    #expect(limit.message(reason: .capacity) == "Sync storage is full. Edits stay on this Mac. Ararat tries again later.")
    #expect(limit.message(reason: .interval) == "Ararat is sending edits less often today. Edits stay on this Mac and are sent later.")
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

@Test func replicaLimitReasonsAndUTCRollover() {
    let midnight = Date(timeIntervalSince1970: 86400)
    func message(_ limit: SyncSendLimit, offset: Double = -36000) -> String? {
        limit.message(now: midnight.addingTimeInterval(offset), zone: TimeZone(secondsFromGMT: 32400)!,
                      locale: Locale(identifier: "en_US"))?.replacingOccurrences(of: "\u{202F}", with: " ")
    }
    for limit in [SyncSendLimit.ordinary(reset: 86400), .pages(reset: 86400)] {
        #expect(message(limit) == "Today’s sync limit is reached. Edits stay on this Mac and are sent after 9:00 AM tomorrow.")
        #expect(message(limit, offset: -1)?.hasSuffix("9:00 AM.") == true)
        #expect(message(limit, offset: 0) == nil)
    }
    #expect(message(.capacity(reset: 86400)) == "Sync storage is full. Edits stay on this Mac. Ararat tries again after 9:00 AM tomorrow.")
    #expect(message(.interval(reset: 86400)) == "Ararat is sending edits less often today. Edits stay on this Mac and are sent after 9:00 AM tomorrow.")
    #expect(message(.validation) == "Ararat couldn’t validate an edit. It stays on this Mac. Other edits still sync.")
    #expect(message(.oversized) == "An edit is too large to sync. It stays on this Mac. If you restored or imported a large folder, move some of its tabs out of the folder. Other edits still sync.")
}

@Test func resetReviewUsesSectionFourCopy() throws {
    for (reason, message) in [
        (SyncResetReason.clockConflict, "Ararat can’t confirm when this Mac last synced."),
        (.missingProofs, "Ararat can’t verify the changes made while this Mac was away.")
    ] {
        for (n, detail, title) in [
            (0, "To continue, match your other Macs.", "Match your other Macs?"),
            (1, "This Mac has 1 local edit that hasn’t been sent. To continue, discard it and match your other Macs.", "Discard 1 local edit and match your other Macs?"),
            (2, "This Mac has 2 local edits that haven’t been sent. To continue, discard them and match your other Macs.", "Discard 2 local edits and match your other Macs?")
        ] {
            let review = SyncResetReview(reason: reason, edits: UInt64(n), generation: 3)
            #expect(review.heading == "Sync stopped on this Mac")
            #expect(review.message == message)
            let choice = try #require(review.choice)
            #expect(choice.detail == detail)
            #expect(choice.button == "Match Other Macs…")
            #expect(choice.title == title)
            #expect(choice.body == (n == 0 ? nil : "This Mac will be updated to match your other Macs. The discarded edits can’t be recovered."))
            #expect(choice.confirm == (n == 0 ? "Match" : "Discard and Match"))
            #expect(choice.cancel == "Cancel")
        }
    }
    let changed = SyncResetReview(reason: .membershipChanged, edits: 2, generation: 4)
    #expect(changed.heading == "Sync stopped on this Mac")
    #expect(changed.message == "Ararat can’t verify the changes made while this Mac was away.")
    #expect(changed.choice == nil)
    let matched = "This Mac could no longer verify all changes since it last finished syncing. This Mac has been updated to match your other Macs."
    #expect(WorkspaceSyncStatus.matchMessage(discarded: 0) == matched)
    #expect(WorkspaceSyncStatus.matchMessage(discarded: 2) == matched + " Unsent edits on this Mac were discarded.")
}

@Test func busyRelayBacksOffWhenRetryAfterIsUnusable() {
    let start = ContinuousClock.now
    var pace = SyncPace(now: start)
    for (i, header) in [nil, "-1", "Wed, 21 Oct 2015 07:28:00 GMT", "86401", "18446744073709551616", "+8", ""].enumerated() {
        let delay = SyncPlatformAdapter.retryDelay(header)
        #expect(delay == nil)
        let deadline = pace.relayBusy(delay, at: start, jitter: 0)
        #expect(deadline == start + .seconds(min(6 << i, 192)))
    }
    #expect(SyncPlatformAdapter.retryDelay("86400") == 86400)
}
