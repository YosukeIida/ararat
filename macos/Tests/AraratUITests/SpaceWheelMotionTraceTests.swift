import Testing
import AppKit
@testable import AraratUI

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
        spring.verdict([late], preCommitOffset: 0, onset: onset).firstMovingSlot
    }
    #expect(check([first, second]) == first.slot)
    #expect(check([stale, second]) == second.slot)
    #expect(check([stale]) == nil)
    #expect(check([second]) == nil)
    #expect(check([delayed, second]) == nil)
    let stalled = spring.verdict([late], preCommitOffset: 0, onset: [held, second])
    #expect(stalled.conditions["first_frame_moving"] == false)
    #expect(stalled.missed == 0)
    let heldBeforeSubmit = spring.verdict([late], preCommitOffset: spring.from, onset: [held, second])
    #expect(heldBeforeSubmit.conditions["first_frame_moving"] == false)
    let missing = spring.verdict([late], onset: [delayed, second])
    #expect(missing.inconclusive.contains("first_frame_moving"))
    #expect(missing.missed == 2)
    #expect(missing.observed == 1)
    #expect(spring.verdict([held, second], onset: [first]).conditions["first_frame_moving"] == false)
}
