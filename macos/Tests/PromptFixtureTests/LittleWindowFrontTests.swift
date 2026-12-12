import AppKit
import Testing
@testable import Ararat

@Test @MainActor
func failedTextEditLaunchLeavesNoTemporaryDocument() throws {
    let check = LittleWindowCheckState()
    try "Little Window".write(to: check.document, atomically: true, encoding: .utf8)
    #expect(check.cleanup())
    #expect(!FileManager.default.fileExists(atPath: check.document.path))
}

@Test @MainActor
func onlyTheFirstExternalOpenImmediatelyAfterActivationRestoresWindows() {
    let front = LittleWindowFront()
    front.previousPID = 42
    #expect(front.takeCandidate(now: 10) == nil)
    front.activated(at: 10, mouseDown: false)
    #expect(front.takeCandidate(now: 10.1)?.pid == 42)
    #expect(front.takeCandidate(now: 10.2) == nil)
    front.activated(at: 11, mouseDown: false)
    #expect(front.takeCandidate(now: 14) == nil)
    front.activated(at: 15, mouseDown: true)
    #expect(front.takeCandidate(now: 15.1) == nil)
    front.activated(at: 16, mouseDown: false)
    front.cancel()
    #expect(front.takeCandidate(now: 16.1) == nil)
}

@Test @MainActor
func inputWhileOpeningAnExternalURLCancelsWindowRestoration() throws {
    let front = LittleWindowFront()
    front.previousPID = 42
    front.activated(at: 10, mouseDown: false)
    let candidate = try #require(front.takeCandidate(now: 10.1))
    #expect(front.takeCandidate(now: 10.2) == nil)
    #expect(front.canRestore(candidate, active: true))
    #expect(!front.canRestore(candidate, active: false))
    front.cancel()
    #expect(!front.canRestore(candidate, active: true))
}

@Test
func onlyOlderPageWindowsAboveTheFirstForeignWindowMoveBackToFront() throws {
    let stack: [LittleWindowFront.Entry] = [(1, 11), (1, 12), (3, 13), (1, 14), (1, 15), (2, 16), (1, 17), (2, 18)]
    let plan = try #require(LittleWindowFront.plan(stack, previousPID: 2, pages: [11, 12, 15, 17], new: 11))
    #expect(plan.anchor == 16)
    #expect(plan.move == [15, 12])
    #expect(LittleWindowFront.plan(stack, previousPID: 4, pages: [12], new: 11) == nil)
}
