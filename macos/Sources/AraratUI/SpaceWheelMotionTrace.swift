import AppKit

public enum SpaceWheelMotionCurve {
    public struct Frame {
        public let t: Double
        public let offset: Double
        public init(t: Double, offset: Double) { self.t = t; self.offset = offset }
    }

    static func approachConditions(frames: [Frame]) -> [String: Bool] {
        ["monotone_approach": !frames.isEmpty && zip(frames, frames.dropFirst())
            .allSatisfy { abs($1.offset) <= abs($0.offset) + 2 },
         "landed": frames.last.map { abs($0.offset) <= 2 } ?? false]
    }

    public static func conditions(frames: [Frame], from: Double, pitch: Double) -> [String: Bool] {
        let pairs = Array(zip(frames, frames.dropFirst()))
        var verdict = approachConditions(frames: frames)
        verdict["first_frame_full_offset"] = frames.first.map { abs($0.offset - from) <= abs(from) * 0.15 } ?? false
        verdict["no_late_jump"] = !frames.isEmpty && pairs.filter { $0.1.t >= 0.06 }
            .allSatisfy { abs($1.offset - $0.offset) <= pitch * 0.25 }
        return verdict
    }

    struct Refresh {
        let slot: Double
        let read: Double
        let period: Double
        let offset: Double
    }

    struct Spring {
        let from: Double
        let response: Double
        let damping: Double
        let duration: Double
        let halfPixel: Double

        private var omega: Double { 2 * .pi / response }
        private var decay: Double { damping * omega }
        private var frequency: Double { omega * sqrt(1 - damping * damping) }
        private var peakSpeed: Double {
            abs(from) * omega * exp(-decay * atan2(frequency, decay) / frequency)
        }

        func position(_ time: Double) -> Double {
            let t = max(0, time)
            return from * exp(-decay * t) * (cos(frequency * t) + decay / frequency * sin(frequency * t))
        }

        func verdict(_ frames: [Refresh]) -> (conditions: [String: Bool], missed: Int, repeats: Int) {
            guard let first = frames.first else {
                return (["first_frame_moving": false, "no_jump": false, "no_hitch": false], 0, 0)
            }
            let initialMisses = max(0, Int(floor((first.slot - 0.0005) / first.period)))
            var missed = initialMisses
            var repeats = 0
            var jumped = false
            let phaseStep = min(first.slot, first.period) / 8
            let positions = (0...8).map { Double($0) * phaseStep }
            let source = Refresh(slot: 0, read: 0, period: first.period, offset: from)
            var lastNew = source
            for (previous, frame) in zip([source] + frames, frames) {
                let gaps = previous.slot == 0 ? 0 :
                    max(0, Int(((frame.slot - previous.slot) / previous.period).rounded()) - 1)
                missed += gaps
                let timingError = abs(lastNew.read - lastNew.slot) + abs(frame.read - frame.slot)
                // The phase grid can miss an extremum between points. Both endpoints contribute to the speed bound.
                let error = 2 * halfPixel + peakSpeed * (phaseStep + timingError)
                let displacements = positions.map { phase in
                    abs(position(frame.slot - phase) - position(lastNew.slot - phase))
                }
                let observed = abs(frame.offset - lastNew.offset)
                if observed <= halfPixel {
                    if gaps == 0, abs(frame.offset - previous.offset) <= halfPixel,
                       previous.slot > 0, previous.slot == lastNew.slot,
                       (displacements.min() ?? 0) > error {
                        repeats += 1
                    }
                    continue
                }
                let landingResidual = frame.slot + abs(frame.read - frame.slot) >= duration ? abs(position(duration)) : 0
                if observed > (displacements.max() ?? 0) + error + landingResidual {
                    jumped = true
                }
                lastNew = frame
            }
            return (["first_frame_moving": initialMisses == 0 && abs(first.offset - from) > halfPixel,
                     "no_jump": frames.count > 1 && !jumped, "no_hitch": repeats == 0], missed, repeats)
        }
    }
}

@MainActor
final class SpaceWheelMotionTrace {
    static let enabled = CommandLine.arguments.contains("--ararat-trace-space-scroll")
        || CommandLine.arguments.contains("--ararat-screen=space-wheel-motion")

    static let samplesMotion = !CommandLine.arguments.contains("--ararat-wheel-no-sampling")

    var start: CFTimeInterval?
    var samples: [[String: Any]] = []
    var marks: [[String: Any]] = []
    var switches = 0
    var sampleCounts: [String: Int] = [:]
    var displayLink: CADisplayLink?
    var schedule: (TimeInterval, @escaping @MainActor @Sendable () -> Void) -> Void = { delay, action in
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: action)
    }
    private var animation: (spring: SpaceWheelMotionCurve.Spring, time: Double)?
    private var refreshes: [SpaceWheelMotionCurve.Refresh] = []
    private var landing: Double?
    private var previousTarget: Double?
    private(set) var conditions: [String: Bool] = [:]

    func animationStarted(from: Double, response: Double, damping: Double, duration: Double,
                          scale: Double, at time: Double) {
        guard let start else { return }
        animation = (.init(from: from, response: response, damping: damping,
                           duration: duration, halfPixel: 0.5 / scale), time - start)
        mark("animation-start", detail: "from=\(from) response=\(response) damping=\(damping) duration=\(duration)")
    }

    func begin(_ detail: String) {
        finish("interrupted-by-next-switch")
        switches += 1
        start = CACurrentMediaTime()
        samples = []
        marks = []
        animation = nil
        refreshes = []
        landing = nil
        previousTarget = nil
        mark("switch", detail: detail)
    }

    func mark(_ name: String, detail: String = "") {
        guard let start else { return }
        let time = CACurrentMediaTime() - start
        if name == "spring-completed" { landing = time }
        marks.append(["t": time, "name": name, "detail": detail])
    }

    func sample(_ pages: [[String: Any]], source: String, displayLink: CADisplayLink? = nil) {
        guard let start else { return }
        let time = CACurrentMediaTime() - start
        var sample: [String: Any] = ["t": time, "source": source, "pages": pages]
        if let displayLink, displayLink.duration > 0 {
            let timestamp = displayLink.timestamp - start
            let target = displayLink.targetTimestamp - start
            let period = displayLink.duration
            let slot = previousTarget.flatMap { abs($0 - timestamp) < period / 4 ? $0 : nil } ?? timestamp
            previousTarget = target
            sample["refresh"] = ["slot": slot, "timestamp": timestamp, "target": target, "period": period]
            if let animation, slot > animation.time, slot <= (landing ?? .infinity) + period,
               slot - animation.time > (refreshes.last?.slot ?? 0),
               let active = pages.first(where: { $0["active"] as? Bool == true }),
               let offset = active["offset"] as? Double, let origin = active["origin"] as? Double {
                // Why associate with the previous target: the callback runs before its own target is displayed.
                refreshes.append(.init(slot: slot - animation.time,
                                       read: time - animation.time, period: period, offset: offset - origin))
            }
        }
        samples.append(sample)
        sampleCounts[source, default: 0] += 1
    }

    func finish(_ reason: String) {
        guard let start else { return }
        mark("trace-end", detail: reason)
        var verdict: [String: Bool] = [:]
        var refreshCounts: [String: Int] = [:]
        if let animation {
            let frames: [SpaceWheelMotionCurve.Frame] = samples.compactMap { sample in
                guard ["display-link", "check-timer"].contains(sample["source"] as? String ?? ""),
                      let t = sample["t"] as? Double, t >= animation.time,
                      let pages = sample["pages"] as? [[String: Any]],
                      let active = pages.first(where: { $0["active"] as? Bool == true && $0["animation"] as? Bool == true }),
                      let offset = active["offset"] as? Double else { return nil }
                return SpaceWheelMotionCurve.Frame(t: t - animation.time, offset: offset)
            }
            verdict = SpaceWheelMotionCurve.approachConditions(frames: frames)
            if Self.samplesMotion {
                let result = animation.spring.verdict(refreshes)
                verdict.merge(result.conditions) { _, new in new }
                refreshCounts = ["observed": refreshes.count, "missed_samples": result.missed,
                                 "suspected_hitches": result.repeats]
            }
            if !["presentation-finished", "check-complete"].contains(reason) { verdict.removeValue(forKey: "landed") }
            conditions.merge(verdict) { $0 && $1 }
        }
        let value: [String: Any] = ["trace": "space-wheel-motion", "switch": switches, "conditions": verdict,
                                    "start": start, "samples": samples, "marks": marks, "refresh_counts": refreshCounts,
                                    "frame_evidence": "presentation-layer approximation", "sampling": Self.samplesMotion]
        if let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]) {
            FileHandle.standardError.write(data)
            FileHandle.standardError.write(Data([10]))
        }
        self.start = nil
        displayLink?.invalidate()
        displayLink = nil
    }
}
