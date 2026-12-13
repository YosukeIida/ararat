import AppKit
import Testing
@testable import Ararat

@Test @MainActor
func privateSiblingSelectionRequiresOnlyTheFirstWindowToBeKey() {
    let check = PrivateWindowCheckState()
    #expect(!check.readyForSiblingSelection(firstKey: false, secondKey: true))
    #expect(check.details["first_key_before_selection"] as? Bool == false)
    #expect(check.details["second_key_before_selection"] as? Bool == true)
    #expect(!check.readyForSiblingSelection(firstKey: false, secondKey: false))
    #expect(!check.readyForSiblingSelection(firstKey: true, secondKey: true))
    #expect(!check.readyForSiblingSelection(firstKey: true, secondKey: nil))
    #expect(check.details["first_key_before_selection"] as? Bool == true)
    #expect(check.details["second_key_before_selection"] as? String == "unknown")
    #expect(!check.readyForSiblingSelection(firstKey: nil, secondKey: false))
    #expect(check.details["first_key_before_selection"] as? String == "unknown")
    #expect(check.details["second_key_before_selection"] as? Bool == false)
    #expect(check.readyForSiblingSelection(firstKey: true, secondKey: false))
    #expect(check.details["first_key_before_selection"] as? Bool == true)
    #expect(check.details["second_key_before_selection"] as? Bool == false)
}

@Test @MainActor
func privateCommandTimingDistinguishesInitialTabAdoption() {
    #expect(PrivateWindowCheckState.initialTabState([]) == "no_tab")
    #expect(PrivateWindowCheckState.initialTabState([nil]) == "unassigned")
    #expect(PrivateWindowCheckState.initialTabState(["initial"]) == "adopted")
    #expect(PrivateWindowCheckState.initialTabState(nil) == "unknown")
    #expect(PrivateWindowCheckState.initialTabState(["initial", nil]) == "unknown")
}

@Test @MainActor
func commandBarActivationUsesAnExternalAppWithAnOnscreenNormalWindow() {
    let windows: [[String: Any]] = [
        [kCGWindowOwnerPID as String: 1 as pid_t, kCGWindowLayer as String: 0],
        [kCGWindowOwnerPID as String: 2 as pid_t, kCGWindowLayer as String: 3],
        [kCGWindowOwnerPID as String: 3 as pid_t, kCGWindowLayer as String: 0],
        [kCGWindowOwnerPID as String: 4 as pid_t, kCGWindowLayer as String: 0],
    ]
    #expect(Runtime.commandBarActivationTarget(windows, frontPID: 4, ownPID: 1) == 4)
    #expect(Runtime.commandBarActivationTarget(windows, frontPID: 1, ownPID: 1) == 3)
    #expect(Runtime.commandBarActivationTarget(Array(windows.prefix(2)), frontPID: 2, ownPID: 1) == nil)
}

@Test @MainActor
func backgroundCommandBarMustBeBelowTheFrontWindowAndAboveItsParent() {
    func window(_ number: Int, _ pid: pid_t, layer: Int = 0) -> [String: Any] {
        [kCGWindowNumber as String: number, kCGWindowOwnerPID as String: pid, kCGWindowLayer as String: layer]
    }
    let front = window(10, 1)
    let panel = window(20, 2)
    let host = window(30, 2)
    func passes(_ windows: [[String: Any]]) -> Bool {
        Runtime.commandBarBehindFrontApp(windows, frontPID: 1, panel: 20, parent: 30)
    }
    #expect(passes([front, panel, host]))
    #expect(!passes([panel, front, host]))
    #expect(!passes([window(20, 2, layer: 3), front, host]))
    #expect(!passes([front, host, panel]))
    #expect(!passes([panel, host]))
}

@Test @MainActor
func commandBarTimeoutDiagnosticsAreSerializableWithoutAHost() throws {
    _ = NSApplication.shared
    let runtime = Runtime(windowID: "commandbar-diagnostics")
    runtime.browserCheckPhase = 11
    runtime.commandBarFrontPID = 42
    let diagnostics = runtime.commandBarCheckDiagnostics()
    #expect(diagnostics["phase"] as? Int == 11)
    #expect(diagnostics["target_pid"] as? pid_t == 42)
    #expect(diagnostics["front_pid"] != nil)
    #expect(diagnostics["bar_open"] as? Bool == false)
    #expect(diagnostics["switcher_open"] as? Bool == false)
    #expect(diagnostics["key_window"] != nil)
    #expect(diagnostics["first_responder"] != nil)
    #expect(diagnostics["bar_rows"] != nil)
    _ = try JSONSerialization.data(withJSONObject: diagnostics)
}
