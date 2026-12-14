import Testing
import AppKit
import WheelWaitStack
@testable import AraratUI

@Test @MainActor
func wheelWindowEncodesMatchTheSwitchClockAndRestoreTheMethod() throws {
    _ = NSApplication.shared
    let host = NSWindow(contentRect: .zero, styleMask: .borderless, backing: .buffered, defer: false)
    let panel = NSPanel(contentRect: .zero, styleMask: .borderless, backing: .buffered, defer: false)
    panel.isRestorable = true
    let method = try #require(class_getInstanceMethod(NSWindow.self, #selector(NSWindow.encodeRestorableState(with:))))
    let coder = NSKeyedArchiver(requiringSecureCoding: true)
    var calls = 0
    let stub: @convention(block) (NSWindow, NSCoder) -> Void = { window, received in
        #expect(window === panel)
        #expect(received === coder)
        calls += 1
    }
    let implementation = imp_implementationWithBlock(stub)
    let original = method_setImplementation(method, implementation)
    defer {
        method_setImplementation(method, original)
        imp_removeBlock(implementation)
    }
    let trace = SpaceWheelMotionTrace(measuresMainThread: true, schedulerRequested: true)
    defer { trace.stopSampling() }
    trace.observeWindowEncodes(host: host)
    trace.observeWindowEncodes(host: host)
    trace.begin("first")
    let start = try #require(trace.start)
    trace.animationStarted(from: 173, response: 0.25, damping: 0.88, duration: 0.4, scale: 1, at: start)
    let before = CACurrentMediaTime() - start
    panel.encodeRestorableState(with: coder)
    let after = CACurrentMediaTime() - start
    coder.finishEncoding()
    #expect(calls == 1)
    #expect(trace.windowEncodes.count == 1)
    let entry = try #require(trace.windowEncodes.first)
    let begin = try #require(entry["start_s"] as? Double)
    let end = try #require(entry["end_s"] as? Double)
    #expect(before <= begin && begin <= end && end <= after)
    #expect(entry["window_class"] as? String == String(cString: object_getClassName(panel)))
    #expect(entry["window_number"] as? Int == panel.windowNumber)
    #expect(entry["host_window_number"] as? Int == host.windowNumber)
    #expect(entry["main_window_number"] != nil)
    #expect(entry["main_window_number"] as? Int == NSApp.mainWindow?.windowNumber)
    #expect(entry["is_restorable"] as? Bool == true)
    #expect(panel.isRestorable)
    #expect(JSONSerialization.isValidJSONObject(entry))
    trace.begin("next")
    #expect(trace.windowEncodes.isEmpty)
    trace.stopSampling()
    #expect(method_getImplementation(method) == implementation)
    let ordinary = SpaceWheelMotionTrace(measuresMainThread: true, schedulerRequested: false)
    ordinary.observeWindowEncodes(host: host)
    #expect(method_getImplementation(method) == implementation)
}

#if arch(arm64)
@Test @MainActor
func wheelWaitStackRefusesTheCallingMainThread() {
    wheel_register_main()
    let stack = wheel_capture_wait()
    #expect(String(cString: stack.status) == "target")
    #expect(stack.count == 0)
    #expect(stack.suspended_ns == 0)
}

@Test @MainActor
func wheelWaitStackKeepsBoundedCallersOnWaitingSamplesOnly() throws {
    let start = CACurrentMediaTime()
    let probe = WheelSchedulerProbe(start: start)
    Thread.sleep(forTimeInterval: 0.080)
    let report = probe.finish(origin: start)
    #expect(JSONSerialization.isValidJSONObject(report))
    let rows = try #require(report["samples"] as? [[String: Any]])
    var attempts = 0
    var previous = -1.0
    var captured = false
    for row in rows {
        guard let stack = row["wait_stack"] as? [String: Any] else { continue }
        attempts += 1
        #expect(row["run_state"] as? Int32 == TH_STATE_WAITING)
        let time = try #require(stack["wall_s"] as? Double)
        let cost = try #require(stack["cost_s"] as? Double)
        #expect(time >= previous + 0.004)
        #expect(time >= (try #require(row["wall_s"] as? Double)))
        previous = time + cost
        let frames = try #require(stack["frames"] as? [String])
        #expect(frames.count <= 24)
        #expect(frames.allSatisfy { !$0.contains("/") })
        if frames.count > 1 {
            #expect(stack["kern_return"] as? Int32 == KERN_SUCCESS)
            #expect(try #require(stack["suspend_resume_s"] as? Double) > 0)
            captured = frames.contains { $0.contains("libsystem_kernel") } || captured
        }
    }
    #expect((1...6).contains(attempts))
    #expect(captured)
}
#endif

@Test @MainActor
func wheelSchedulerRequiresBothMotionDiagnosticsAndExplicitOptIn() throws {
    for (motion, requested) in [(false, false), (false, true), (true, false), (true, true)] {
        let trace = SpaceWheelMotionTrace(measuresMainThread: motion, schedulerRequested: requested)
        trace.begin("switch")
        #expect(trace.scheduler == nil)
        trace.animationStarted(from: 173, response: 0.25, damping: 0.88, duration: 0.4, scale: 1,
                               at: CACurrentMediaTime())
        #expect((trace.scheduler != nil) == (motion && requested))
        trace.begin("interruption")
        #expect(trace.scheduler == nil)
        trace.finish("test")
    }
}

@Test @MainActor
func wheelSchedulerSamplesTheMainThreadBeforeReplyAndBoundsTheWindow() async throws {
    let start = CACurrentMediaTime()
    let probe = WheelSchedulerProbe(start: start)
    try await Task.sleep(for: .milliseconds(90))
    let report = probe.finish(origin: start)
    #expect(JSONSerialization.isValidJSONObject(report))
    let rows = try #require(report["samples"] as? [[String: Any]])
    #expect((2...70).contains(rows.count))
    let end = try #require(report["end_s"] as? Double)
    #expect(abs(end - 0.070) < 0.000001)
    #expect(rows.first?["run_state"] as? Int32 == TH_STATE_RUNNING)
    var previous = 0.0
    var maxGap = 0.0
    var cpu = 0.0
    for row in rows {
        let wall = try #require(row["wall_s"] as? Double)
        let gap = try #require(row["gap_s"] as? Double)
        let current = try #require(row["cpu_s"] as? Double)
        #expect(current >= cpu)
        #expect(wall >= previous && wall < end)
        #expect(gap == wall - previous)
        #expect(row["kern_return"] as? Int32 == KERN_SUCCESS)
        #expect(row["run_state"] as? Int32 != nil)
        maxGap = max(maxGap, gap)
        previous = wall
        cpu = current
    }
    #expect(report["max_gap_s"] as? Double == max(maxGap, end - previous))
}

@Test @MainActor
func wheelMainThreadTracePairsFirstEntriesWithTheReplyPerSwitch() throws {
    let trace = SpaceWheelMotionTrace(measuresMainThread: true)
    trace.begin("first")
    trace.recordEntry("display-link")
    #expect(trace.mainThread.isEmpty)
    trace.mark("main-queue-after-submit")
    let before = Double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)) / 1e9
    trace.mark("space-reply-end")
    let reply = try #require(trace.mainThread["space-reply-end"])
    let wall = try #require(reply["wall_s"] as? Double)
    let cpu = try #require(reply["cpu_s"] as? Double)
    #expect(cpu >= before)
    #expect(cpu <= Double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)) / 1e9)
    #expect((reply["run_loop_mode"] as? String) == RunLoop.main.currentMode?.rawValue)
    #expect(reply["run_loop_mode"] != nil)
    #expect(try #require(trace.mainThread["main-queue-after-submit"]?["wall_s"] as? Double) <= wall)
    for name in ["display-link", "check-timer", "before-sources"] {
        trace.recordEntry(name)
        let first = try #require(trace.mainThread[name]?["wall_s"] as? Double)
        #expect(first >= wall)
        #expect(try #require(trace.mainThread[name]?["cpu_s"] as? Double) >= cpu)
        trace.recordEntry(name)
        #expect(trace.mainThread[name]?["wall_s"] as? Double == first)
    }
    #expect(JSONSerialization.isValidJSONObject(trace.mainThread))
    trace.finish("test")
    trace.recordEntry("replay")
    #expect(trace.mainThread["replay"] == nil)
    trace.begin("next")
    #expect(trace.mainThread.isEmpty)
    trace.finish("test")
}

@Test @MainActor
func wheelMainThreadTraceSkipsUninstrumentedSwitches() {
    let trace = SpaceWheelMotionTrace()
    trace.begin("switch")
    trace.mark("space-reply-end")
    trace.recordEntry("check-timer")
    trace.mark("main-queue-after-submit")
    #expect(trace.mainThread.isEmpty)
    trace.finish("test")
}

@Test @MainActor
func wheelMotionTraceKeepsSamplesAndMarksOnTheSameSwitchClock() throws {
    let trace = SpaceWheelMotionTrace()
    trace.begin("settle 4->3")
    trace.mark("settleScroll", detail: "from=240 to=0")
    trace.sample([["page": "space-column", "offset": 240.0]], source: "display-link")
    trace.sample([["page": "space-column", "offset": 100.0]], source: "check-timer")
    #expect(trace.switches == 1)
    #expect(trace.marks.compactMap { $0["name"] as? String } == ["switch", "settleScroll"])
    #expect(trace.sampleCounts == ["display-link": 1, "check-timer": 1])
    let samples = trace.samples.compactMap { $0["t"] as? Double }
    #expect(samples.count == 2 && samples[0] >= 0 && samples[1] >= samples[0])
    trace.finish("test-complete")
    #expect(trace.start == nil)
    trace.mark("outside-switch")
    #expect(trace.marks.count == 3)
    trace.begin("next switch")
    #expect(trace.switches == 2 && trace.samples.isEmpty && trace.marks.count == 1)
    trace.finish("test-complete")
}

@Test @MainActor
func wheelMotionConditionsRejectPartialStartsAndRestarts() {
    typealias Frame = SpaceWheelMotionCurve.Frame
    let partial = [Frame(t: 0.1, offset: 100), Frame(t: 0.18, offset: 60), Frame(t: 0.25, offset: 0)]
    #expect(SpaceWheelMotionCurve.conditions(frames: partial, from: 260, pitch: 260)["first_frame_full_offset"] == false)
    let jump = [Frame(t: 0.01, offset: 260), Frame(t: 0.065, offset: 190), Frame(t: 0.1, offset: 0)]
    #expect(SpaceWheelMotionCurve.conditions(frames: jump, from: 260, pitch: 260)["no_late_jump"] == false)
    let restart = [Frame(t: 0.01, offset: 260), Frame(t: 0.03, offset: 200), Frame(t: 0.05, offset: 250), Frame(t: 0.3, offset: 0)]
    #expect(SpaceWheelMotionCurve.conditions(frames: restart, from: 260, pitch: 260)["monotone_approach"] == false)
    #expect(SpaceWheelMotionCurve.conditions(frames: [], from: 260, pitch: 260).values.allSatisfy { !$0 })
    let omega = 2 * Double.pi / SidebarMetrics.spaceSwitchResponse
    let decay = SidebarMetrics.spaceSwitchDamping * omega
    let frequency = sqrt(omega * omega - decay * decay)
    let frames = (0...36).map { index in
        let time = Double(index) / 60
        return Frame(t: time, offset: 260 * exp(-decay * time) * (cos(frequency * time) + decay / frequency * sin(frequency * time)))
    }
    #expect(SpaceWheelMotionCurve.conditions(frames: frames, from: 260, pitch: 260).values.allSatisfy { $0 })
}

@Test @MainActor
func interruptedSwitchesDoNotHaveToLandButCompletedSwitchesDo() throws {
    let trace = SpaceWheelMotionTrace()
    trace.begin("first")
    trace.animationStarted(from: 240, response: 0.25, damping: 0.88, duration: 0.4, scale: 1, at: try #require(trace.start))
    trace.sample([["active": true, "animation": true, "offset": 240.0]], source: "check-timer")
    trace.finish("interrupted-by-next-switch")
    #expect(trace.inconclusive.contains("first_frame_moving"))
    #expect(trace.conditions["landed"] == nil)
    trace.begin("second")
    trace.animationStarted(from: 240, response: 0.25, damping: 0.88, duration: 0.4, scale: 1, at: try #require(trace.start))
    trace.sample([["active": true, "animation": true, "offset": 240.0]], source: "check-timer")
    trace.finish("check-complete")
    #expect(trace.conditions["landed"] == false)
}

@Test
func wheelSpringDistinguishesSamplingGapsFromJumpsAndHolds() {
    let spring = SpaceWheelMotionCurve.Spring(from: -173, response: 0.25, damping: 0.88,
                                             duration: 0.4, halfPixel: 0.5)
    let period = 1.0 / 60
    let frames = (1...10).map { index in
        let time = Double(index) * period - 0.004
        return SpaceWheelMotionCurve.Refresh(slot: time, read: time, period: period,
                                             offset: spring.position(time))
    }
    #expect(spring.verdict(frames).conditions.values.allSatisfy { $0 })

    var gap = frames
    gap.remove(at: 3)
    #expect(spring.verdict(gap).missed == 1)
    #expect(spring.verdict(gap).conditions.values.allSatisfy { $0 })

    var shiftedSample = frames
    let sample = shiftedSample[3]
    shiftedSample[3] = .init(slot: sample.slot, read: sample.read, period: period, offset: sample.offset + 25)
    #expect(spring.verdict(shiftedSample).conditions["no_jump"] == true)
    #expect(spring.verdict(Array(frames.dropFirst())).inconclusive.contains("first_frame_moving"))

    for original in [frames, gap] {
        var jump = original
        let index = jump.firstIndex { $0.slot == frames[4].slot }!
        let sample = jump[index]
        jump[index] = .init(slot: sample.slot, read: sample.read, period: period, offset: 50)
        #expect(spring.verdict(jump).conditions["no_jump"] == false)
    }

    var held = frames
    held[0] = .init(slot: held[0].slot, read: held[0].read, period: period, offset: spring.from)
    #expect(spring.verdict(held).conditions["first_frame_moving"] == false)
    #expect(spring.verdict(held).conditions["no_jump"] == true)
    let heldWithPreCommitSample = spring.verdict(held, preCommitOffset: 0)
    #expect(heldWithPreCommitSample.conditions["first_frame_moving"] == false)
    #expect(heldWithPreCommitSample.preStart == nil)
    #expect(heldWithPreCommitSample.firstMovingSlot == nil)

    var repeated = frames
    repeated[3] = .init(slot: frames[3].slot, read: frames[3].read, period: period, offset: frames[2].offset)
    #expect(spring.verdict(repeated).conditions["no_hitch"] == false)
    #expect(spring.verdict(repeated).conditions["no_jump"] == true)
}

@Test
func wheelSpringAllowsOneMatchingPreCommitSlot() {
    let spring = SpaceWheelMotionCurve.Spring(from: -173, response: 0.25, damping: 0.88,
                                             duration: 0.4, halfPixel: 0.5)
    let period = 1.0 / 60
    let frames = (0...7).map { index in
        let slot = 0.003 + Double(index) * period
        return SpaceWheelMotionCurve.Refresh(slot: slot, read: slot, period: period,
                                             offset: index == 0 ? 0 : spring.position(slot))
    }
    let verdict = spring.verdict(frames, preCommitOffset: 0)
    #expect(verdict.preStart?.offset == 0)
    #expect(verdict.preStart?.until == frames[1].read)
    #expect(verdict.firstMovingSlot == frames[1].slot)
    #expect(verdict.conditions["first_frame_moving"] == true)
    #expect(verdict.conditions["no_jump"] == true)
    #expect(spring.verdict(frames, preCommitOffset: 0.001).conditions["no_jump"] == false)

    var twoStale = frames
    twoStale[1] = .init(slot: frames[1].slot, read: frames[1].read, period: period, offset: 0)
    #expect(spring.verdict(twoStale, preCommitOffset: 0).conditions["first_frame_moving"] == false)

    var missingNext = frames
    missingNext.remove(at: 1)
    let missing = spring.verdict(missingNext, preCommitOffset: 0)
    #expect(missing.conditions["first_frame_moving"] == nil)
    #expect(missing.inconclusive.contains("first_frame_moving"))
    #expect(missing.missed == 1)
}

@Test
func wheelSpringRequiresAnOnTimePresentationReadForMissingOnset() {
    typealias Refresh = SpaceWheelMotionCurve.Refresh
    let spring = SpaceWheelMotionCurve.Spring(from: -173, response: 0.25, damping: 0.88,
                                             duration: 0.4, halfPixel: 0.5)
    let period = 1.0 / 60
    let late = Refresh(slot: 0.038, read: 0.039, period: period, offset: -130)
    let first = Refresh(slot: 0.005, read: 0.006, period: period, offset: -171)
    let second = Refresh(slot: 0.022, read: 0.023, period: period, offset: -155)
    let held = Refresh(slot: first.slot, read: first.read, period: period, offset: spring.from)
    let stale = Refresh(slot: first.slot, read: first.read, period: period, offset: 0)
    let delayed = Refresh(slot: first.slot, read: 0.034, period: period, offset: -136)
    func check(_ onset: [Refresh]) -> Double? {
        spring.verdict([late], preCommitOffset: 0, onset: onset, submitOutermost: true).firstMovingSlot
    }
    #expect(check([first, second]) == first.slot)
    for outermost in [false, nil] {
        let nested = spring.verdict([late], onset: [first, second], submitOutermost: outermost)
        #expect(nested.inconclusive.contains("first_frame_moving"))
        #expect(nested.firstMovingSlot == nil)
        #expect(spring.verdict([first, second], submitOutermost: outermost).firstMovingSlot == first.slot)
    }
    #expect(check([stale, second]) == second.slot)
    #expect(check([stale]) == nil)
    #expect(check([second]) == nil)
    #expect(check([delayed, second]) == nil)
    let stalled = spring.verdict([late], preCommitOffset: 0, onset: [held, second], submitOutermost: true)
    #expect(stalled.conditions["first_frame_moving"] == false)
    #expect(stalled.missed == 0)
    let heldBeforeSubmit = spring.verdict([late], preCommitOffset: spring.from, onset: [held, second], submitOutermost: true)
    #expect(heldBeforeSubmit.conditions["first_frame_moving"] == false)
    let missing = spring.verdict([late], onset: [delayed, second], submitOutermost: true)
    #expect(missing.inconclusive.contains("first_frame_moving"))
    #expect(missing.missed == 2)
    #expect(missing.observed == 1)
    #expect(spring.verdict([held, second], onset: [first], submitOutermost: true).conditions["first_frame_moving"] == false)
}

@Test
func wheelSpringCannotDecideMotionBeforeHalfAPixel() {
    typealias Refresh = SpaceWheelMotionCurve.Refresh
    let spring = SpaceWheelMotionCurve.Spring(from: -173, response: 0.25, damping: 0.88,
                                             duration: 0.4, halfPixel: 0.5)
    let period = 1.0 / 60
    let early = Refresh(slot: 0.00054, read: 0.00064, period: period, offset: spring.from)
    let next = Refresh(slot: early.slot + period, read: early.read + period, period: period, offset: -161)
    #expect(spring.verdict([early]).inconclusive.contains("first_frame_moving"))
    #expect(spring.verdict([early, next]).firstMovingSlot == next.slot)
    #expect(spring.verdict([next], onset: [early], submitOutermost: true).firstMovingSlot == next.slot)
    let held = Refresh(slot: early.slot, read: 0.004, period: period, offset: spring.from)
    #expect(spring.verdict([held, next]).conditions["first_frame_moving"] == false)
}

@Test
func wheelSpringRecognizesEnclosingTransactions() async {
    let results: [Bool?] = await withCheckedContinuation { continuation in
        Thread.detachNewThread {
            func submit() -> Bool? {
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                CATransaction.commit()
                return SpaceWheelMotionTrace.isOutermostAfterCommit()
            }
            let outermost = submit()
            CATransaction.begin()
            let explicit = submit()
            CATransaction.commit()
            let layer = CALayer()
            layer.opacity = 0.5
            let implicit = submit()
            CATransaction.flush()
            continuation.resume(returning: [outermost, explicit, implicit])
        }
    }
    #expect(results == [true, false, false])
}
