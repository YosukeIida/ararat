import Foundation

struct SyncPace {
    enum Work { case edit, visits, idle }

    private(set) var active = false
    private(set) var receive: ContinuousClock.Instant
    private var last: ContinuousClock.Instant
    private var jitter: Duration = .zero
    private(set) var edit: ContinuousClock.Instant
    private(set) var visits: ContinuousClock.Instant
    private var connectionRetry: ContinuousClock.Instant?
    private var nextActivation: ContinuousClock.Instant
    private var nextReconnect: ContinuousClock.Instant
    var retryAfter: ContinuousClock.Instant
    var writesAfter: ContinuousClock.Instant

    init(now: ContinuousClock.Instant) {
        nextActivation = now
        nextReconnect = now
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

    mutating func failed(_ error: String?, failures: Int, at now: ContinuousClock.Instant,
                         jitter: Double) -> ContinuousClock.Instant {
        connectionRetry = nil
        let delay: Double
        switch error {
        case let reason? where reason.hasPrefix("Sync is busy. Retry in "):
            delay = Double(reason.split(separator: " ").dropLast().last ?? "") ?? 60
        case let reason? where reason.hasPrefix("Waiting for the exclusive sync lease."):
            delay = reason.split(separator: " ").compactMap { Double($0) }.first ?? 60
        case "Relay returned HTTP 429":
            delay = 60
        case "Relay request failed":
            let deadline = now + .seconds(max(active ? 15 : 300, Double(3 << failures)) + jitter)
            connectionRetry = deadline
            return deadline
        default:
            let backoff = error == "Relay is reclaiming snapshot storage" ? 5 : Double(3 << failures)
            return now + .seconds(backoff + jitter)
        }
        retryAfter = now + .seconds(delay + jitter)
        return retryAfter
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
        receive = wake || active ? now : last + .seconds(300) + jitter
    }

    mutating func retry(at now: ContinuousClock.Instant) {
        connectionRetry = nil
        receive = now
    }

    mutating func retryLease(at now: ContinuousClock.Instant) {
        writesAfter = now
        edit = now
        visits = now
    }

    mutating func reconnected(at now: ContinuousClock.Instant) {
        guard active else { return }
        let due = max(now, nextReconnect)
        connectionRetry = due
        receive = due
        edit = due
        if due == now { nextReconnect = now + .seconds(5) }
    }

    mutating func received(at now: ContinuousClock.Instant, jitter: Double) {
        connectionRetry = nil
        last = now
        self.jitter = .seconds(jitter)
        receive = now + .seconds(active ? 15 : 300) + self.jitter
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

extension SyncDailyLimit {
    func message(now: Date = Date(), zone: TimeZone = .current, locale: Locale = .current) -> String {
        let prefix = "Today’s sync limit is reached. Edits stay on this Mac and are sent "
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
