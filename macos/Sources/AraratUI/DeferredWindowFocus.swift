import AppKit

@MainActor
final class DeferredWindowFocus {
    private var observer: NSObjectProtocol?

    func request(from view: NSView, _ focus: @escaping @MainActor (NSWindow) -> Void) {
        cancel()
        guard let window = view.window else { return }
        if window.isKeyWindow {
            focus(window)
            return
        }
        observer = NotificationCenter.default.addObserver(
            forName: NSWindow.didBecomeKeyNotification, object: window, queue: nil
        ) { [weak self, weak view, weak window] _ in
            MainActor.assumeIsolated {
                guard let self, let window, window.isKeyWindow else { return }
                self.cancel()
                if view?.window === window { focus(window) }
            }
        }
    }

    func cancel() {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        observer = nil
    }

    isolated deinit { cancel() }
}
