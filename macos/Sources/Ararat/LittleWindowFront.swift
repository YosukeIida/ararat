import AppKit

@MainActor
final class LittleWindowFront: NSObject {
    typealias Entry = (pid: pid_t, number: Int)

    var previousPID: pid_t?
    private var activation: TimeInterval?

    func start() {
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(switched(_:)),
            name: NSWorkspace.didActivateApplicationNotification, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(becameActive),
            name: NSApplication.didBecomeActiveNotification, object: nil)
        NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown, .keyDown]) { event in
            self.cancel()
            return event
        }
    }

    @objc private func switched(_ note: Notification) {
        guard let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
              app.processIdentifier != getpid() else { return }
        previousPID = app.processIdentifier
        cancel()
    }

    @objc private func becameActive() {
        activated(at: ProcessInfo.processInfo.systemUptime, mouseDown: NSEvent.pressedMouseButtons != 0)
    }

    func activated(at time: TimeInterval, mouseDown: Bool) {
        activation = mouseDown ? nil : time
    }

    func cancel() { activation = nil }

    func takePreviousPID(now: TimeInterval = ProcessInfo.processInfo.systemUptime) -> pid_t? {
        defer { cancel() }
        guard let activation, now - activation < 1 else { return nil }
        return previousPID
    }

    static func stack() -> [Entry] {
        let info = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
        return (info as? [[String: Any]] ?? []).compactMap { row in
            guard row[kCGWindowLayer as String] as? Int == 0,
                  let pid = row[kCGWindowOwnerPID as String] as? pid_t,
                  let number = row[kCGWindowNumber as String] as? Int else { return nil }
            return (pid, number)
        }
    }

    nonisolated static func plan(_ stack: [Entry], previousPID: pid_t, pages: Set<Int>, new: Int)
        -> (anchor: Int, move: [Int])? {
        guard let index = stack.firstIndex(where: { $0.pid == previousPID }) else { return nil }
        let move = stack[..<index].reversed().map(\.number).filter { $0 != new && pages.contains($0) }
        return (stack[index].number, move)
    }

    static func restore(_ owner: Runtime, previousPID: pid_t, new: NSWindow) {
        let pages = owner.windowTree.flatMap { runtime in
            [runtime.host?.window()].compactMap { $0 } + runtime.littleWindows.compactMap(\.window)
        }
        guard let plan = plan(stack(), previousPID: previousPID, pages: Set(pages.map(\.windowNumber)),
                              new: new.windowNumber) else { return }
        for number in plan.move {
            pages.first { $0.windowNumber == number }?.order(.below, relativeTo: plan.anchor)
        }
    }
}
