import AppKit
import Testing
@testable import Ararat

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
    let diagnostics = runtime.commandBarCheckDiagnostics()
    #expect(diagnostics["phase"] as? Int == 11)
    #expect(diagnostics["bar_open"] as? Bool == false)
    #expect(diagnostics["switcher_open"] as? Bool == false)
    #expect(diagnostics["key_window"] != nil)
    #expect(diagnostics["first_responder"] != nil)
    #expect(diagnostics["bar_rows"] != nil)
    _ = try JSONSerialization.data(withJSONObject: diagnostics)
}
