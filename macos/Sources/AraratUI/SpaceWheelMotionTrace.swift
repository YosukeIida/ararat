import AppKit
import os

public enum SpaceWheelMotionCurve {
    public static let jumpTimingTolerance = "one refresh per endpoint"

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

    // Only the report-only drawn capture uses these checks because it lacks display-link slot timing.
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

        var initialMisses: Int { max(0, Int(floor((slot - 0.0005) / period))) }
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

        private func canResolveMotion(at read: Double) -> Bool {
            abs(position(min(read, .pi / frequency)) - from) > halfPixel
        }

        func verdict(_ main: [Refresh], preCommitOffset: Double? = nil, onset: [Refresh] = [],
                     submitOutermost: Bool? = nil)
            -> (conditions: [String: Bool], inconclusive: Set<String>, observed: Int, missed: Int, repeats: Int,
              preStart: (offset: Double, until: Double)?, firstMovingSlot: Double?) {
            var frames = main
            if submitOutermost == true, let next = main.first, next.initialMisses > 0,
               let first = onset.first, first.slot > 0, first.initialMisses == 0,
               first.read < first.period + 0.0005 {
                let prefix = onset.prefix(2).prefix { frame in
                    frame.slot <= frame.read && frame.read < frame.slot + frame.period &&
                        frame.slot < next.slot - next.period / 2 && frame.read < next.slot
                }
                frames.insert(contentsOf: prefix, at: 0)
            }
            guard let first = frames.first else {
                return ([:], ["first_frame_moving", "no_jump", "no_hitch"], 0, 0, 0, nil, nil)
            }
            let initialMisses = first.initialMisses
            let preStart = initialMisses == 0 && preCommitOffset == first.offset && abs(first.offset - from) > halfPixel
            let skipFirst = preStart || !canResolveMotion(at: first.read)
            let firstNew = skipFirst ? frames.dropFirst().first : first
            let missingOnset = initialMisses > 0 || (skipFirst && !(firstNew.map {
                $0.slot - first.slot <= 1.5 * first.period && canResolveMotion(at: $0.read)
            } ?? false))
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
                if preStart, previous.slot == 0 { continue }
                let timingError = abs(lastNew.read - lastNew.slot) + abs(frame.read - frame.slot)
                // The phase grid can miss an extremum between points. Both endpoints contribute to the speed bound.
                let baseError = 2 * halfPixel + peakSpeed * phaseStep
                let repeatError = baseError + peakSpeed * timingError
                let displacements = positions.map { phase in
                    abs(position(frame.slot - phase) - position(lastNew.slot - phase))
                }
                let observed = abs(frame.offset - lastNew.offset)
                if observed <= halfPixel {
                    if gaps == 0, abs(frame.offset - previous.offset) <= halfPixel,
                       previous.slot > 0, previous.slot == lastNew.slot,
                       (displacements.min() ?? 0) > repeatError {
                        repeats += 1
                    }
                    continue
                }
                let jumpError = baseError + peakSpeed * (lastNew.period + frame.period)
                let landingResidual = frame.slot + frame.period >= duration ? abs(position(duration)) : 0
                if observed > (displacements.max() ?? 0) + jumpError + landingResidual {
                    jumped = true
                }
                lastNew = frame
            }
            var conditions = ["no_hitch": repeats == 0]
            var inconclusive: Set<String> = []
            if missingOnset {
                inconclusive.insert("first_frame_moving")
            } else if let firstNew {
                conditions["first_frame_moving"] = (!preStart || firstNew.offset != first.offset)
                    && abs(firstNew.offset - from) > halfPixel
            }
            if jumped || frames.count > 1 {
                conditions["no_jump"] = !jumped
            } else {
                inconclusive.insert("no_jump")
            }
            return (conditions, inconclusive, frames.count, missed, repeats,
                    preStart ? firstNew.map { (offset: first.offset, until: $0.read) } : nil,
                    conditions["first_frame_moving"] == true ? firstNew?.slot : nil)
        }
    }
}

final class WheelOnsetProbe: NSObject, Sendable {
    private struct Target {
        let layer: CALayer
        let origin: Double
        let start: Double
    }

    private struct State {
        var target: Target?
        var frames: [SpaceWheelMotionCurve.Refresh] = []
        var missedEarlySlot = false
        var stopped = false
    }

    private let state = OSAllocatedUnfairLock(uncheckedState: State())

    @MainActor
    init(screen: NSScreen) {
        super.init()
        nonisolated(unsafe) let link = screen.displayLink(target: self, selector: #selector(sample(_:)))
        Thread.detachNewThread { [self] in
            link.add(to: .current, forMode: .default)
            while !state.withLockUnchecked({ $0.stopped }) {
                RunLoop.current.run(mode: .default, before: Date(timeIntervalSinceNow: 0.1))
            }
            link.invalidate()
        }
    }

    func observe(_ layer: CALayer, origin: Double, start: Double) {
        state.withLockUnchecked { $0.target = Target(layer: layer, origin: origin, start: start) }
    }

    @objc private func sample(_ link: CADisplayLink) {
        guard let page = state.withLockUnchecked({ $0.target }), link.duration > 0 else { return }
        let slot = link.timestamp - page.start
        guard slot > 0, slot <= 2 * link.duration + 0.0005,
              let offset = page.layer.presentation()?.transform.m41 else { return }
        let read = CACurrentMediaTime() - page.start
        state.withLockUnchecked { state in
            guard state.target?.start == page.start else { return }
            guard read < link.targetTimestamp - page.start else {
                if state.frames.isEmpty { state.missedEarlySlot = true }
                return
            }
            state.frames.append(.init(slot: slot, read: read, period: link.duration, offset: offset - page.origin))
        }
    }

    func finish() -> (frames: [SpaceWheelMotionCurve.Refresh], missedEarlySlot: Bool) {
        state.withLockUnchecked { state in
            state.target = nil
            defer {
                state.frames.removeAll()
                state.missedEarlySlot = false
            }
            return (state.frames, state.missedEarlySlot)
        }
    }

    func stop() {
        state.withLockUnchecked { $0.stopped = true }
    }
}

@MainActor
package struct SpaceWheelWork {
    let start: CFTimeInterval

    package init?() {
        guard SpaceScrollTrace.enabled else { return nil }
        start = CACurrentMediaTime()
    }

    package func end(_ operation: String) {
        let end = CACurrentMediaTime()
        os_signpost(.event, log: SpaceWheelMotionTrace.log, name: "SpaceWheelWork",
                    "%{public}@ start=%{public}.9f end=%{public}.9f", operation, start, end)
    }
}

@MainActor
final class SpaceWheelMotionTrace {
    static let enabled = CommandLine.arguments.contains("--ararat-trace-space-scroll")
        || CommandLine.arguments.contains("--ararat-screen=space-wheel-motion")

    static let samplesMotion = !CommandLine.arguments.contains("--ararat-wheel-no-sampling")
    static let diagnosesLayers = samplesMotion && CommandLine.arguments.contains("--ararat-screen=space-wheel-motion")
    private static let proxyKeyPath = "transform.translation.x"

    var start: CFTimeInterval?
    var samples: [[String: Any]] = []
    var marks: [[String: Any]] = []
    private let measuresMainThread: Bool
    private let measuresScheduler: Bool
    private(set) var scheduler: WheelSchedulerProbe?
    private var restoreWindowMethod: (() -> Void)?
    private(set) var windowEncodes: [[String: Any]] = []
    private(set) var mainThread: [String: [String: Any]] = [:]
    var switches = 0
    var sampleCounts: [String: Int] = [:]
    var displayLink: CADisplayLink?
    var onsetProbe: WheelOnsetProbe?
    var schedule: (TimeInterval, @escaping @MainActor @Sendable () -> Void) -> Void = { delay, action in
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: action)
    }
    private var animation: (spring: SpaceWheelMotionCurve.Spring, time: Double)?
    private var refreshes: [SpaceWheelMotionCurve.Refresh] = []
    private var landing: Double?
    private var previousTarget: Double?
    private var firstRefreshPage: String?
    var submitOutermost: Bool?
    private var observers: [CFRunLoopObserver] = []
    fileprivate static let log = OSLog(subsystem: "Ararat", category: .pointsOfInterest)

    init(measuresMainThread: Bool = SpaceScrollTrace.enabled && SpaceWheelMotionTrace.diagnosesLayers,
         schedulerRequested: Bool = CommandLine.arguments.contains("--ararat-wheel-scheduler")) {
        self.measuresMainThread = measuresMainThread
        measuresScheduler = measuresMainThread && schedulerRequested
    }

    func recordEntry(_ name: String) {
        guard measuresMainThread, let start, mainThread[name] == nil,
              name == "space-reply-end" || name == "main-queue-after-submit" || mainThread["space-reply-end"] != nil
        else { return }
        let wall = CACurrentMediaTime() - start
        var cpu = timespec()
        let seconds = clock_gettime(CLOCK_THREAD_CPUTIME_ID, &cpu) == 0
            ? Double(cpu.tv_sec) + Double(cpu.tv_nsec) / 1e9 : nil
        mainThread[name] = ["wall_s": wall, "cpu_s": seconds as Any? ?? NSNull(),
                            "run_loop_mode": RunLoop.main.currentMode?.rawValue as Any? ?? NSNull()]
    }

    func observeWindowEncodes(host: NSWindow?) {
        guard measuresScheduler, restoreWindowMethod == nil else { return }
        let selector = #selector(NSWindow.encodeRestorableState(with:))
        guard let method = class_getInstanceMethod(NSWindow.self, selector),
              method != class_getInstanceMethod(NSResponder.self, selector) else { return }
        let original = method_getImplementation(method)
        typealias Encode = @convention(c) (NSWindow, Selector, NSCoder) -> Void
        let encode = unsafeBitCast(original, to: Encode.self)
        let block: @convention(block) (NSWindow, NSCoder) -> Void = { [weak self, weak host] window, coder in
            guard let self, let start = self.start else {
                encode(window, selector, coder)
                return
            }
            let windowClass = object_getClassName(window)
            let number = window.windowNumber
            let restorable = window.isRestorable
            let main = NSApp.mainWindow?.windowNumber
            let browser = host?.windowNumber
            let begin = CACurrentMediaTime()
            encode(window, selector, coder)
            let end = CACurrentMediaTime()
            guard self.start == start else { return }
            self.windowEncodes.append(["start_s": begin - start, "end_s": end - start,
                                       "window_class": String(cString: windowClass),
                                       "window_number": number, "is_restorable": restorable,
                                       "main_window_number": main as Any? ?? NSNull(),
                                       "host_window_number": browser as Any? ?? NSNull()])
        }
        let hook = imp_implementationWithBlock(block)
        method_setImplementation(method, hook)
        restoreWindowMethod = {
            method_setImplementation(method, original)
            imp_removeBlock(hook)
        }
    }

    nonisolated static func isOutermostAfterCommit() -> Bool? {
        let selector = NSSelectorFromString("currentState")
        guard let method = class_getClassMethod(CATransaction.self, selector),
              let encoding = method_getTypeEncoding(method), String(cString: encoding) == "I16@0:8" else { return nil }
        typealias State = @convention(c) (AnyClass, Selector) -> UInt32
        let state = unsafeBitCast(method_getImplementation(method), to: State.self)
        switch state(CATransaction.self, selector) {
        case 0: return true
        case 1, 2: return false
        default: return nil
        }
    }

    private var transactions: [[String: Any]] = []
    private(set) var conditions: [String: Bool] = [:]
    private(set) var inconclusive: Set<String> = []

    func animationStarted(from: Double, response: Double, damping: Double, duration: Double,
                          scale: Double, at time: Double) {
        guard let start else { return }
        animation = (.init(from: from, response: response, damping: damping,
                           duration: duration, halfPixel: 0.5 / scale), time - start)
        mark("animation-start", detail: "from=\(from) response=\(response) damping=\(damping) duration=\(duration)")
        if measuresScheduler {
            scheduler = WheelSchedulerProbe(start: time)
        }
    }

    func observeOnset(layer: CALayer, origin: Double) {
        guard let start, let animation else { return }
        onsetProbe?.observe(layer, origin: origin, start: start + animation.time)
    }

    func begin(_ detail: String) {
        finish("interrupted-by-next-switch")
        switches += 1
        start = CACurrentMediaTime()
        samples = []
        marks = []
        mainThread.removeAll(keepingCapacity: true)
        windowEncodes.removeAll(keepingCapacity: true)
        animation = nil
        refreshes = []
        landing = nil
        previousTarget = nil
        firstRefreshPage = nil
        transactions = []
        submitOutermost = nil
        mark("switch", detail: detail)
        if SpaceScrollTrace.enabled && Self.diagnosesLayers { observeRunLoop() }
    }

    private func observeRunLoop() {
        let points: [(CFRunLoopActivity, Int, String)] = [
            (.beforeTimers, Int.min, "before-timers"),
            (.beforeTimers, Int.max, "before-timers-end"),
            (.beforeSources, Int.min, "before-sources"),
            (.beforeWaiting, Int.min, "before-waiting-start"),
            (.beforeWaiting, 1_999_999, "before-waiting-1999999"),
            (.beforeWaiting, 2_000_001, "before-waiting-2000001"),
            (.beforeWaiting, Int.max, "before-waiting-end"),
            (.afterWaiting, Int.min, "after-waiting"),
            (.exit, 1_999_999, "exit-1999999"),
            (.exit, 2_000_001, "exit-2000001")
        ]
        for (activity, order, name) in points {
            let observer = CFRunLoopObserverCreateWithHandler(nil, activity.rawValue, true, order) { [weak self] _, _ in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    self.recordEntry(name)
                    guard order == 1_999_999 || order == 2_000_001 else { self.mark(name); return }
                    let idle = Self.isOutermostAfterCommit()
                    self.mark(name, detail: "transaction_open=" + (idle.map { String(!$0) } ?? "unknown"))
                }
            }
            guard let observer else { continue }
            CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
            observers.append(observer)
        }
    }

    func mark(_ name: String, detail: String = "") {
        guard let start else { return }
        let time = CACurrentMediaTime() - start
        if name == "space-reply-end" || name == "main-queue-after-submit" || name == "refreshLook" {
            recordEntry(name)
        }
        if SpaceScrollTrace.enabled && (name == "space-reply-matched" || name == "main-queue-after-submit") {
            os_signpost(.event, log: Self.log, name: "SpaceWheel", "switch=%{public}d %{public}@ t=%{public}.6f",
                        switches, name, time)
        }
        if name == "spring-completed" { landing = time }
        marks.append(["t": time, "name": name, "detail": detail])
    }

    func transaction(stage: String, layer: CALayer?, hostTime: Double, disableActions: Bool) {
        guard let start else { return }
        var record = Self.layerRead(layer, presentation: nil, at: hostTime, includePresentation: false)
        record["stage"] = stage
        record["t"] = hostTime - start
        record["disable_actions"] = disableActions
        transactions.append(record)
    }

    static func layerRead(_ layer: CALayer?, presentation: CALayer?, at hostTime: Double,
                          includePresentation: Bool = true) -> [String: Any] {
        var result: [String: Any] = [
            "key_path": proxyKeyPath, "read_property": "presentation().transform.m41", "host_time": hostTime,
            "model_layer": layer.map { ObjectIdentifier($0).debugDescription } as Any? ?? NSNull()
        ]
        if includePresentation {
            result["presentation_nil"] = presentation == nil
            result["presentation_layer"] = presentation.map { ObjectIdentifier($0).debugDescription } as Any? ?? NSNull()
        }
        guard let layer else { return result }
        result["layer_time"] = layer.convertTime(hostTime, from: nil)
        var chain: [[String: Any]] = []
        var ancestor: CALayer? = layer
        while let current = ancestor {
            let localTime = current.convertTime(hostTime, from: nil)
            let animations: [[String: Any]] = (current.animationKeys() ?? []).sorted().compactMap { key in
                guard let animation = current.animation(forKey: key) else { return nil }
                let path = (animation as? CAPropertyAnimation)?.keyPath
                return ["key": key, "key_path": path as Any? ?? NSNull(), "fill_mode": animation.fillMode.rawValue,
                        "begin_time": animation.beginTime, "begin_minus_layer_time": animation.beginTime - localTime,
                        "type": String(describing: type(of: animation))]
            }
            var entry: [String: Any] = ["layer": ObjectIdentifier(current).debugDescription,
                                        "model_transform": matrix(current.transform), "animations": animations]
            if includePresentation {
                let visible = current === layer ? presentation : current.presentation()
                entry["presentation_transform"] = visible.map { matrix($0.transform) } as Any? ?? NSNull()
                entry["presentation_animation_keys"] = visible?.animationKeys()?.sorted() ?? []
            }
            chain.append(entry)
            ancestor = current.superlayer
        }
        result["layer_chain"] = chain
        return result
    }

    private static func matrix(_ value: CATransform3D) -> [CGFloat] {
        [value.m11, value.m12, value.m13, value.m14, value.m21, value.m22, value.m23, value.m24,
         value.m31, value.m32, value.m33, value.m34, value.m41, value.m42, value.m43, value.m44]
    }

    func sample(_ pages: [[String: Any]], source: String, displayLink: CADisplayLink? = nil,
                layerRead: [String: Any]? = nil, at sampleTime: CFTimeInterval? = nil) {
        guard let start else { return }
        let time = (sampleTime ?? CACurrentMediaTime()) - start
        var sample: [String: Any] = ["t": time, "source": source, "pages": pages]
        if let layerRead { sample["layer_read"] = layerRead }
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
                if refreshes.isEmpty { firstRefreshPage = active["id"] as? String }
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
        observers.forEach { CFRunLoopObserverInvalidate($0) }
        observers.removeAll()
        mark("trace-end", detail: reason)
        var schedulerReport = scheduler?.finish(origin: start)
        schedulerReport?["window_encodes"] = restoreWindowMethod == nil ? NSNull() : windowEncodes as Any
        scheduler = nil
        let probe = onsetProbe?.finish()
        let onset = probe?.frames ?? []
        var verdict: [String: Bool] = [:]
        var refreshCounts: [String: Int] = [:]
        var preStart: (offset: Double, until: Double)?
        var firstMovingSlotMs: Double?
        var inconclusiveConditions: Set<String> = []
        if let animation {
            let preCommitSample = samples.last { $0["source"] as? String == "animation-added" }
            let preCommitPage = (preCommitSample?["pages"] as? [[String: Any]])?.first {
                $0["active"] as? Bool == true && $0["id"] as? String == firstRefreshPage
            }
            let preCommitOffset: Double? = {
                guard let offset = preCommitPage?["offset"] as? Double, let origin = preCommitPage?["origin"] as? Double else { return nil }
                return offset - origin
            }()
            if Self.samplesMotion {
                let result = animation.spring.verdict(refreshes, preCommitOffset: preCommitOffset,
                                                      onset: onset, submitOutermost: submitOutermost)
                verdict = result.conditions
                preStart = result.preStart
                firstMovingSlotMs = result.firstMovingSlot.map { $0 * 1000 }
                inconclusiveConditions = result.inconclusive
                if inconclusiveConditions.contains("first_frame_moving") {
                    sampleCounts["onset_gaps", default: 0] += 1
                }
                refreshCounts = ["observed": result.observed, "missed_samples": result.missed,
                                 "suspected_hitches": result.repeats]
            }
            let frames: [(frame: SpaceWheelMotionCurve.Frame, normalizedOffset: Double?)] = samples.compactMap { sample in
                guard ["display-link", "check-timer"].contains(sample["source"] as? String ?? ""),
                      let t = sample["t"] as? Double, t >= animation.time,
                      let pages = sample["pages"] as? [[String: Any]],
                      let active = pages.first(where: { $0["active"] as? Bool == true && $0["animation"] as? Bool == true }),
                      let offset = active["offset"] as? Double else { return nil }
                if let refresh = sample["refresh"] as? [String: Double], let slot = refresh["slot"], slot <= animation.time {
                    return nil
                }
                return (.init(t: t - animation.time, offset: offset), (active["origin"] as? Double).map { offset - $0 })
            }
            let motionFrames = frames.drop { sample in
                guard let preStart else { return false }
                return sample.frame.t < preStart.until && sample.normalizedOffset == preStart.offset
            }
            verdict.merge(SpaceWheelMotionCurve.approachConditions(frames: motionFrames.map(\.frame))) { _, new in new }
            if !["presentation-finished", "check-complete"].contains(reason) { verdict.removeValue(forKey: "landed") }
            conditions.merge(verdict) { $0 && $1 }
            inconclusive.formUnion(inconclusiveConditions)
        }
        var value: [String: Any] = ["trace": "space-wheel-motion", "switch": switches, "conditions": verdict,
                                    "main_thread": mainThread,
                                    "start": start, "samples": samples, "marks": marks, "refresh_counts": refreshCounts,
                                    "submit_outermost": submitOutermost as Any? ?? NSNull(),
                                    "probe_missed_early_slot": probe?.missedEarlySlot as Any? ?? NSNull(),
                                    "onset_probe": onset.map { ["slot": $0.slot, "read": $0.read,
                                                                 "period": $0.period, "offset": $0.offset] },
                                    "frame_evidence": "presentation-layer approximation", "sampling": Self.samplesMotion,
                                    "first_moving_slot_ms": firstMovingSlotMs as Any? ?? NSNull(),
                                    "jump_timing_tolerance": SpaceWheelMotionCurve.jumpTimingTolerance,
                                    "transactions": transactions, "inconclusive_conditions": inconclusiveConditions.sorted(),
                                    "pre_start_offset": preStart.map { $0.offset } as Any? ?? NSNull()]
        value["scheduler"] = schedulerReport
        if let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]) {
            FileHandle.standardError.write(data)
            FileHandle.standardError.write(Data([10]))
        }
        self.start = nil
        if !Self.diagnosesLayers { stopSampling() }
    }

    func stopSampling() {
        restoreWindowMethod?()
        restoreWindowMethod = nil
        onsetProbe?.stop()
        onsetProbe = nil
        displayLink?.invalidate()
        displayLink = nil
    }
}
