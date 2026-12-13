import Testing
@testable import Ararat

@Test func beforeUnloadClicksRequireTheMatchingQuitAttempt() {
    let canAnswer = ScreenQuitConfirmationCheck.canAnswerBeforeUnload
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
