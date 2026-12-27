import AppKit
import AraratEngineAPI

extension CheckWindowWait {
    @MainActor
    static func httpWarningReady(active: Bool, key: Int?, parent: Int, warning: Int, hit: Int) -> Bool {
        keyWindowReady(active && (key == warning || key == parent)) && hit == warning
    }
}

extension Runtime {
    func checkHttpWarning(_ host: any ARWindowHostAPI, tab: any ARTabAPI) -> Bool {
        guard let port = promptFixturePort else { return false }
        let start = "http://127.0.0.1:\(port)/permissions"
        let destination = "http://ararat-http.example.com:\(port)/dialogs"
        switch browserCheckPhase {
        case 101, 103:
            guard tab.url == start, tab.title == "Permissions fixture", !tab.isLoading else { return false }
            if browserCheckPhase == 103 { dialogsScreenChecks["http_back"] = true }
            dialogsScreenTicks = 0
            host.checkNavigate(destination, disposition: "current")
        case 102, 104:
            let button = tab.checkHttpWarningButton(browserCheckPhase == 104)
            guard let window = button["window"] as? NSWindow, window.isVisible,
                  window.parent === host.window(), let view = promptPageCard,
                  let point = (button["point"] as? NSValue)?.pointValue else { return false }
            let hit = NSWindow.windowNumber(at: window.convertPoint(toScreen: point), belowWindowWithWindowNumber: 0)
            guard CheckWindowWait.httpWarningReady(active: NSApp.isActive, key: NSApp.keyWindow?.windowNumber,
                parent: host.window().windowNumber, warning: window.windowNumber, hit: hit) else { return false }
            let page = host.window().convertToScreen(view.convert(view.bounds, to: nil))
            guard abs(page.midX - window.frame.midX) <= 2, page.contains(NSPoint(x: window.frame.midX, y: window.frame.midY)) else { return false }
            dialogsScreenTicks += 1
            guard dialogsScreenTicks >= 8 else { return false }
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                guard let event = NSEvent.mouseEvent(with: type, location: point, modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                    context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseDown ? 1 : 0) else { return false }
                NSApp.postEvent(event, atStart: false)
            }
        case 105:
            guard tab.url == destination, tab.title == "Dialogs fixture", !tab.isLoading else { return false }
            dialogsScreenChecks["http_continue"] = true
            host.checkNavigate(start, disposition: "current")
        default:
            return tab.url == start && tab.title == "Permissions fixture" && !tab.isLoading
        }
        browserCheckPhase += 1
        return false
    }
}
