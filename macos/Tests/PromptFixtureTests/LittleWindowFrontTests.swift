import AppKit
import Testing
@testable import Ararat

@Test @MainActor
func onlyTheFirstExternalOpenImmediatelyAfterActivationRestoresWindows() {
    let front = LittleWindowFront()
    front.previousPID = 42
    #expect(front.takePreviousPID(now: 10) == nil)
    front.activated(at: 10, mouseDown: false)
    #expect(front.takePreviousPID(now: 10.1) == 42)
    #expect(front.takePreviousPID(now: 10.2) == nil)
    front.activated(at: 11, mouseDown: false)
    #expect(front.takePreviousPID(now: 14) == nil)
    front.activated(at: 15, mouseDown: true)
    #expect(front.takePreviousPID(now: 15.1) == nil)
    front.activated(at: 16, mouseDown: false)
    front.cancel()
    #expect(front.takePreviousPID(now: 16.1) == nil)
}

@Test
func onlyOlderPageWindowsAboveTheFirstForeignWindowMoveBackToFront() throws {
    let stack: [LittleWindowFront.Entry] = [(1, 11), (1, 12), (3, 13), (1, 14), (1, 15), (2, 16), (1, 17), (2, 18)]
    let plan = try #require(LittleWindowFront.plan(stack, previousPID: 2, pages: [11, 12, 15, 17], new: 11))
    #expect(plan.anchor == 16)
    #expect(plan.move == [15, 12])
    #expect(LittleWindowFront.plan(stack, previousPID: 4, pages: [12], new: 11) == nil)
}
