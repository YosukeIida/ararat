import Foundation

struct SyncPace {
    enum Work { case edit, visits, idle }

    private(set) var active = false
    private(set) var poll: ContinuousClock.Instant
    private(set) var receive: ContinuousClock.Instant
    private var last: ContinuousClock.Instant
    private var jitter: Duration = .zero
    private(set) var edit: ContinuousClock.Instant
    private(set) var visits: ContinuousClock.Instant
    var failures = 0
    private var recoveryUntil: ContinuousClock.Instant?
    private var nextRecovery: ContinuousClock.Instant
    private var connectionRetry: ContinuousClock.Instant?
    private var nextActivation: ContinuousClock.Instant
    private var nextReconnect: ContinuousClock.Instant
    var retryAfter: ContinuousClock.Instant
    var writesAfter: ContinuousClock.Instant

    init(now: ContinuousClock.Instant) {
        nextActivation = now
        nextRecovery = now
        nextReconnect = now
        poll = now
        receive = now
        last = now
        edit = now + .seconds(15)
        visits = now + .seconds(60)
        retryAfter = now
        writesAfter = now
    }

    func ready(at now: ContinuousClock.Instant) -> Bool {
        now >= retryAfter && now >= (connectionRetry ?? now)
    }

    mutating func failed(_ error: String?, at now: ContinuousClock.Instant,
                         jitter: Double) -> ContinuousClock.Instant {
        if error == "Relay request failed" { return connectionFailed(at: now, jitter: jitter) }
        failures = min(failures + 1, 6)
        connectionRetry = nil
        let delay: Double
        switch error {
        case let reason? where reason.hasPrefix("Sync is busy. Retry in "):
            delay = Double(reason.split(separator: " ").dropLast().last ?? "") ?? 60
        case let reason? where reason.hasPrefix("Waiting for the exclusive sync lease."):
            delay = reason.split(separator: " ").compactMap { Double($0) }.first ?? 60
        case "Relay returned HTTP 429":
            delay = 60
        default:
            let backoff = error == "Relay is reclaiming snapshot storage" ? 5 : Double(3 << failures)
            return now + .seconds(backoff + jitter)
        }
        retryAfter = now + .seconds(delay + jitter)
        return retryAfter
    }

    mutating func relayBusy(_ seconds: UInt64?, at now: ContinuousClock.Instant, jitter: Double) -> ContinuousClock.Instant {
        let backoff = failed(nil, at: now, jitter: jitter)
        retryAfter = seconds.map { now + .seconds(Double($0) + jitter) } ?? backoff
        receive = retryAfter
        return retryAfter
    }

    mutating func connectionFailed(at now: ContinuousClock.Instant, jitter: Double) -> ContinuousClock.Instant {
        if active, let recoveryUntil, now < recoveryUntil {
            let deadline = now + .seconds(2)
            connectionRetry = deadline
            edit = deadline
            return deadline
        }
        failures = min(failures + 1, 6)
        let deadline = now + .seconds(max(active ? 15 : 300, Double(3 << failures)) + jitter)
        connectionRetry = deadline
        return deadline
    }

    mutating func activity(_ value: Bool, at now: ContinuousClock.Instant, wake: Bool = false) {
        guard wake || value != active else { return }
        if connectionRetry != nil && (wake || value) {
            let due = wake ? now : max(now, nextActivation)
            if !wake && due == now { nextActivation = now + .seconds(5) }
            edit = due
            connectionRetry = due > now ? due : nil
        }
        active = value
        receive = wake ? now : active ? max(now, last + .seconds(15)) : last + .seconds(300) + jitter
    }

    mutating func retry(at now: ContinuousClock.Instant) {
        connectionRetry = nil
        receive = now
    }

    static func writeDelay(_ wait: UInt64, lease: Bool, jitter: Double) -> Double {
        let delay = Double(wait) + jitter
        return lease ? min(delay, 60) : delay
    }

    mutating func retryLease(at now: ContinuousClock.Instant) {
        writesAfter = now
        edit = now
        visits = now
    }

    mutating func reconnected(at now: ContinuousClock.Instant) {
        guard active else { return }
        if now >= nextRecovery {
            failures = 0
            recoveryUntil = now + .seconds(10)
            nextRecovery = now + .seconds(60)
        } else if let recoveryUntil, now < recoveryUntil, let connectionRetry, connectionRetry > now {
            return
        }
        let due = max(now, nextReconnect)
        connectionRetry = due
        receive = due
        edit = due
        if due == now { nextReconnect = now + .seconds(5) }
    }

    mutating func waitForReplica(retryAt: UInt64, relayNow: UInt64, at now: ContinuousClock.Instant) {
        let delay = max(retryAt, relayNow) - relayNow
        writesAfter = now + .seconds(Double(delay))
    }

    mutating func received(at now: ContinuousClock.Instant, jitter: Double) {
        connectionRetry = nil
        failures = 0
        recoveryUntil = nil
        last = now
        self.jitter = .seconds(jitter)
        receive = now + .seconds(active ? 15 : 300) + self.jitter
    }

    mutating func polled(at now: ContinuousClock.Instant) {
        poll = now + .seconds(300)
    }

    mutating func checked(at now: ContinuousClock.Instant) {
        if now >= edit { edit = now + .seconds(15) }
    }

    mutating func sentVisits(at now: ContinuousClock.Instant) {
        visits = now + .seconds(60)
    }

    func send(_ work: Work, at now: ContinuousClock.Instant, flush: Bool = false) -> Bool {
        guard ready(at: now), now >= writesAfter else { return false }
        switch work {
        case .idle: return false
        case .edit: return flush || now >= edit
        case .visits: return flush || now >= visits
        }
    }
}

extension SyncSendLimit {
    func message(now: Date = Date(), zone: TimeZone = .current, locale: Locale = .current) -> String? {
        let reset: UInt64
        let reason: SyncDailyLimit.Reason
        switch self {
        case .ordinary(let at), .pages(let at):
            reset = at
            reason = .daily
        case .capacity(let at):
            reset = at
            reason = .capacity
        case .interval(let at):
            reset = at
            reason = .interval
        case .validation:
            return "Ararat couldn’t validate an edit. It stays on this Mac. Other edits still sync."
        case .oversized:
            return "An edit is too large to sync. It stays on this Mac. If you restored or imported a large folder, move some of its tabs out of the folder. If you deleted the space it was in, that space stays on your other Macs until the edit syncs. Other edits still sync."
        }
        guard Double(reset) > now.timeIntervalSince1970 else { return nil }
        return SyncDailyLimit(reset: reset).message(now: now, zone: zone, locale: locale, reason: reason)
    }
}

extension SyncDailyLimit {
    enum Reason: String {
        case daily = "Today’s sync limit is reached. Edits stay on this Mac and are sent "
        case capacity = "Sync storage is full. Edits stay on this Mac. Ararat tries again "
        case interval = "Ararat is sending edits less often today. Edits stay on this Mac and are sent "
    }

    func message(now: Date = Date(), zone: TimeZone = .current, locale: Locale = .current,
                 reason: Reason = .daily) -> String {
        let prefix = reason.rawValue
        guard let reset else { return prefix + "later." }
        let date = Date(timeIntervalSince1970: Double(reset))
        let formatter = DateFormatter()
        formatter.locale = locale
        formatter.timeZone = zone
        formatter.timeStyle = .short
        var calendar = Calendar.current
        calendar.timeZone = zone
        let suffix = calendar.isDate(date, inSameDayAs: now) ? "." : " tomorrow."
        return prefix + "after " + formatter.string(from: date) + suffix
    }
}
