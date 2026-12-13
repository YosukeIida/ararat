import AppKit
import Testing
@testable import Ararat

@Test func beforeUnloadClicksRequireTheMatchingQuitAttempt() {
    let canAnswer = ScreenQuitConfirmationCheck.standard.canAnswerBeforeUnload
    #expect(!canAnswer(true, [true], [], false))
    #expect(!canAnswer(true, [true, true], [false], false))
    #expect(!canAnswer(true, [true], [true, true], true))
    #expect(!canAnswer(true, [true, true], [true], true))
    #expect(canAnswer(true, [true, true], [true, true], true))

    #expect(!canAnswer(false, [true, true], [true, true, false], false))
    #expect(!canAnswer(false, [true, true], [true, true, false, true, true], true))
    #expect(!canAnswer(false, [true, true, true], [true, true, false, true], true))
    #expect(canAnswer(false, [true, true, true], [true, true, false, true, true], true))
}

@Test func quitDispatchRequiresKnownActionsAndOrigins() {
    typealias Event = ScreenQuitPath.Event
    #expect(Event(action: NSSelectorFromString("terminate:")) == .terminate)
    #expect(Event(action: NSSelectorFromString("cr_executeDummyCommand:")) == .flash)
    #expect(Event(action: NSSelectorFromString("hide:")) == nil)
    #expect(Event(action: nil) == nil)
    #expect(Event(origin: .other) == .deferred)
    #expect(Event(origin: .menuKeyboard) == .deferred)
    #expect(Event(origin: .quitAppleEvent) == nil)
    #expect(Event(origin: .commandBar) == nil)
}

@Test func quitPathRequiresAnUnambiguousDispatch() {
    let flash: [ScreenQuitPath.Event] = [.flash, .didSend, .deferred]
    #expect(ScreenQuitPath(step: .shortcut, events: flash) == .chromium)
    #expect(ScreenQuitPath(step: .menu, events: flash) == nil)
    let sequences: [[ScreenQuitPath.Event]] = [[.terminate, .deferred, .didSend], [.terminate, .didSend, .deferred]]
    for sequence in sequences {
        #expect(ScreenQuitPath(step: .shortcut, events: sequence) == .menu)
        #expect(ScreenQuitPath(step: .menu, events: sequence) == .menu)
        #expect(ScreenQuitPath(step: .oldKey, events: sequence) == nil)
        #expect(ScreenQuitPath(step: .shortcut, events: [.flash, .didSend] + sequence) == nil)
    }
    for sequence in sequences + [flash] {
        for index in sequence.indices {
            var missing = sequence
            missing.remove(at: index)
            var extra = sequence
            extra.insert(sequence[index], at: index)
            #expect(ScreenQuitPath(step: .shortcut, events: missing) == nil)
            #expect(ScreenQuitPath(step: .shortcut, events: extra) == nil)
        }
    }
}

@Test func closingNotificationsMustMatchBothAcceptedRoutes() {
    let cases: [(ScreenQuitPath, ScreenQuitPath, [Bool], [Bool])] = [
        (.chromium, .chromium, [true, true], [true, true, false, true, true]),
        (.chromium, .menu, [true, true], [true, true, false, true]),
        (.menu, .chromium, [true], [true, false, true, true]),
        (.menu, .menu, [true], [true, false, true]),
    ]
    for (first, retry, initial, final) in cases {
        let start = ScreenQuitConfirmationCheck(paths: [first])
        let finish = ScreenQuitConfirmationCheck(paths: [first, retry])
        #expect(start.afterStay == initial + [false])
        #expect(start.retryQuit == nil)
        for (_, _, candidate, sequence) in cases {
            #expect(start.canAnswerBeforeUnload(stay: true, panels: [true, true],
                closing: candidate, tryingToQuit: true) == (candidate == initial))
            #expect(finish.canAnswerBeforeUnload(stay: false, panels: [true, true, true],
                closing: sequence, tryingToQuit: true) == (sequence == final))
        }
        for index in final.indices {
            var missing = final
            missing.remove(at: index)
            var extra = final
            extra.insert(final[index], at: index)
            #expect(finish.retryQuit != missing)
            #expect(finish.retryQuit != extra)
        }
        #expect(!start.canAnswerBeforeUnload(stay: true, panels: [true, true], closing: [], tryingToQuit: true))
        #expect(!start.canAnswerBeforeUnload(stay: true, panels: [true, true], closing: initial, tryingToQuit: false))
    }
    #expect(ScreenQuitConfirmationCheck(paths: []).afterStay == nil)
    #expect(ScreenQuitConfirmationCheck(paths: [.menu, .menu, .menu]).retryQuit == nil)
}

@Test func quitBindingChecksAreExplicit() {
    #expect(ScreenQuitBinding(argument: "--ararat-quit-confirm-check") == nil)
    #expect(ScreenQuitBinding(argument: "--ararat-quit-confirm-check=rebound") == .rebound)
    #expect(ScreenQuitBinding(argument: "--ararat-quit-confirm-check=unbound") == .unbound)
    #expect(ScreenQuitBinding(argument: "--ararat-quit-confirm-check=unknown") == nil)
}

@Test func reboundQuitRequiresTheNewKeyAfterTheOldKeyAndRepeat() {
    let steps: [ScreenQuitBinding.Step] = [
        .saved, .oldKey, .shortcut, .panel, .escape, .cancelled,
        .shortcut, .panel, .oldKey, .repeatKey, .shortcut, .accepted,
        .shortcut, .panel, .oldKey, .repeatKey, .shortcut, .accepted,
    ]
    #expect(ScreenQuitBinding.rebound.passed(steps))
    #expect(!ScreenQuitBinding.unbound.passed(steps))
    for index in steps.indices {
        var missing = steps
        missing.remove(at: index)
        #expect(!ScreenQuitBinding.rebound.passed(missing))
    }
}

@Test func unboundQuitRequiresTheMenuAndReturn() {
    let steps: [ScreenQuitBinding.Step] = [
        .saved, .oldKey, .menu, .panel, .escape, .cancelled,
        .menu, .panel, .oldKey, .enter, .accepted,
        .menu, .panel, .oldKey, .enter, .accepted,
    ]
    #expect(ScreenQuitBinding.unbound.passed(steps))
    #expect(!ScreenQuitBinding.rebound.passed(steps))
    #expect(!ScreenQuitBinding.unbound.passed(steps.filter { $0 != .enter }))
    #expect(!ScreenQuitBinding.unbound.passed(steps.filter { $0 != .menu }))
}
