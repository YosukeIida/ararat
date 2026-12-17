import AppKit
import Network

@MainActor
final class SyncActivity: NSObject {
    private let monitor = NWPathMonitor()
    private var connected: Bool?
    private weak var sync: WorkspaceSync?
    private var screensAsleep = false
    private var locked = false
    private var switchedOut = false

    init(sync: WorkspaceSync) {
        self.sync = sync
        super.init()
        for name in [NSApplication.didBecomeActiveNotification, NSApplication.didResignActiveNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(change), name: name, object: NSApp)
        }
        for name in [NSWorkspace.screensDidSleepNotification, NSWorkspace.screensDidWakeNotification,
                     NSWorkspace.sessionDidResignActiveNotification, NSWorkspace.sessionDidBecomeActiveNotification,
                     NSWorkspace.willSleepNotification, NSWorkspace.didWakeNotification] {
            NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(change), name: name, object: nil)
        }
        for name in ["com.apple.screenIsLocked", "com.apple.screenIsUnlocked"] {
            DistributedNotificationCenter.default().addObserver(self, selector: #selector(change), name: .init(name), object: nil)
        }
        monitor.pathUpdateHandler = { [weak self] path in
            let available = path.status == .satisfied
            DispatchQueue.main.async {
                guard let self else { return }
                if self.connected == false && available { self.sync?.networkRestored() }
                self.connected = available
            }
        }
        monitor.start(queue: .main)
        update(wake: false)
    }

    deinit { monitor.cancel() }

    @objc private func change(_ event: Notification) {
        switch event.name {
        case NSWorkspace.willSleepNotification:
            sync?.flushBeforeSuspension()
            return
        case NSWorkspace.screensDidSleepNotification: screensAsleep = true
        case NSWorkspace.screensDidWakeNotification: screensAsleep = false
        case NSWorkspace.sessionDidResignActiveNotification: switchedOut = true
        case NSWorkspace.sessionDidBecomeActiveNotification: switchedOut = false
        case Notification.Name("com.apple.screenIsLocked"): locked = true
        case Notification.Name("com.apple.screenIsUnlocked"): locked = false
        default: break
        }
        update(wake: event.name == NSWorkspace.didWakeNotification)
    }

    private func update(wake: Bool) {
        sync?.changeActivity(NSApp.isActive && !screensAsleep && !locked && !switchedOut, wake: wake)
    }
}
