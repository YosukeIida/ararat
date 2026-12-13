#if ARARAT_SPARKLE_VM && DEBUG
import AppKit
import AraratEngineAPI
import Darwin
import Foundation
import Sparkle

enum SparkleVM {
    static let app = Bundle.main.bundleURL.resolvingSymlinksInPath()
    static let root = app.deletingLastPathComponent()
    static let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? ""
    @MainActor static var requestedRestart = false

    static let stay = build == "1000" && FileManager.default.fileExists(atPath: root.appendingPathComponent("stay").path)
    @MainActor private static var events = ""

    @MainActor private final class QuitDispatch: NSObject {
        let item: NSMenuItem
        var menu = false

        init(_ item: NSMenuItem) { self.item = item }

        @objc func willSend(_ notification: Notification) {
            guard !menu, let sender = notification.userInfo?["MenuItem"] as? NSMenuItem,
                  sender === item else { record("failed"); return }
            menu = true
        }
    }

    @MainActor private static var dispatch: QuitDispatch?

    @MainActor static func trace(_ event: String) {
        guard stay else { return }
        if event.hasPrefix("quit ") {
            if let dispatch {
                trace(dispatch.menu ? "cmd-q menu" : "cmd-q chromium")
            }
            let expected = events.contains("cmd-q\n") ? 1 : 0
            if events.split(separator: "\n").filter({ $0.hasPrefix("quit ") }).count != expected {
                record("failed")
            }
        }
        if ["will-relaunch", "cmd-q", "cmd-q menu", "cmd-q chromium", "dispatched", "alive"].contains(event) {
            lifecycleLog.notice("sparkle_vm \(event, privacy: .public)")
        }
        events += "\(event)\n"
        try! events.write(to: root.appendingPathComponent("events"), atomically: true, encoding: .utf8)
    }

    @MainActor static func observeStay(_ updates: AppUpdates) {
        guard let runtime = Launcher.runtime, let host = runtime.host, let adapter = runtime.adapter,
              let space = runtime.snapshot.shownSpaceId else { record("failed"); return }
        let url = "http://127.0.0.1:8765/stay"
        adapter.openCommandURL(url, expectedSpace: space, profile: host.profileDirectory())
        enum Phase { case loading, arming, installer, recovering, manual, settled }
        var phase = Phase.loading
        var live = ""
        let deadline = ProcessInfo.processInfo.systemUptime + 150
        var previous = ""
        @MainActor func tick(_ timer: Timer) {
            let modal = NSApp.modalWindow
            let trying = host.checkTryingToQuit()
            let closing = host.isClosingAll()
            let tabs = host.tabs()
            let page = tabs.first as? any ARTabAPI
            let ready = tabs.count == 1 && page != nil && host.activeItemId() == page?.itemId &&
                page?.url == url && page?.isLoading == false && (page?.navigationCount ?? 0) > 0
            let armed = ready && page?.liveId == live && page?.checkHasBeforeUnload() == true
            let state = "\(phase) live=\(page?.liveId ?? "-") ready=\(ready) armed=\(armed) modal=\(modal != nil) pending=\(runtime.quitConfirmation.isPending) trying=\(trying) closing=\(closing)"
            if state != previous {
                FileHandle.standardError.write(Data("\(state)\n".utf8))
                previous = state
            }
            if ProcessInfo.processInfo.systemUptime >= deadline {
                timer.invalidate()
                trace("blocked \(phase)")
                record("failed")
                return
            }
            guard ready, let tab = page else { return }
            if phase == .loading {
                live = tab.liveId
                tab.prepareCheckBeforeUnload()
                phase = .arming
                return
            }
            guard tab.liveId == live, !live.isEmpty, !runtime.quitConfirmation.isPending else { return }
            let idle = modal == nil && runtime.hasUsableHost && !trying
            switch phase {
            case .loading:
                break
            case .arming:
                guard idle, armed else { return }
                trace("armed")
                phase = .installer
                updates.restartToUpdate()
            case .installer, .manual:
                if phase == .manual && idle && events.contains("cancelled\n") {
                    phase = .settled
                    return
                }
                let attempt: [Substring] = phase == .installer ? ["will-relaunch", "quit local sparkle"] : ["quit local sparkle", "dispatched"]
                let steps = events.split(separator: "\n").filter { !$0.hasPrefix("cycle-finished ") }
                guard steps.suffix(2).elementsEqual(attempt), trying, closing,
                      let modal, modal !== host.window(), modal.isVisible,
                      let content = modal.contentView else { return }
                func buttons(_ view: NSView) -> [NSButton] {
                    (view as? NSButton).map { [$0] } ?? view.subviews.flatMap(buttons)
                }
                let actions = buttons(content).filter { $0.isEnabled && !$0.isHiddenOrHasHiddenAncestor }
                let cancel = actions.filter { $0.keyEquivalent == "\u{1b}" }
                guard cancel.count == 1, actions.filter({ $0.keyEquivalent == "\r" }).count == 1 else { return }
                phase = phase == .installer ? .recovering : .settled
                cancel[0].performClick(nil)
                trace("stay")
            case .recovering:
                guard idle, armed else { return }
                NSApp.activate()
                host.window().makeKeyAndOrderFront(nil)
                guard NSApp.isActive, host.window().isKeyWindow, host.window().isVisible,
                      adapter.session.queue.sync(execute: { adapter.session.store?.settings().warnBeforeQuitting }) == true
                else { return }
                guard let item = NSApp.mainMenu?.items.compactMap({ $0.submenu?.item(withTag: 34031) }).first,
                      let menu = item.menu, item.action == #selector(NSApplication.terminate(_:)),
                      item.keyEquivalent == "q", item.keyEquivalentModifierMask == .command else { return }
                let observer = QuitDispatch(item)
                dispatch = observer
                NotificationCenter.default.addObserver(observer, selector: #selector(QuitDispatch.willSend),
                                                       name: NSMenu.willSendActionNotification, object: menu)
                defer {
                    NotificationCenter.default.removeObserver(observer)
                    dispatch = nil
                }
                trace("survived")
                phase = .manual
                runtime.sendQuitKey(host)
            case .settled:
                guard idle, armed else { return }
                timer.invalidate()
                trace("alive")
                record("observed")
            }
        }
        let timer = Timer(timeInterval: 0.1, repeats: true) { timer in
            MainActor.assumeIsolated { tick(timer) }
        }
        RunLoop.main.add(timer, forMode: .default)
        RunLoop.main.add(timer, forMode: .modalPanel)
    }

    static func prepare() {
        var guest: Int32 = 0
        var size = MemoryLayout.size(ofValue: guest)
        guard sysctlbyname("kern.hv_vmm_present", &guest, &size, nil, 0) == 0, guest == 1,
              root.deletingLastPathComponent().path == NSHomeDirectory() + "/Applications",
              root.lastPathComponent.hasPrefix("ararat-update."),
              app.lastPathComponent == "Ararat Preview.app",
              Bundle.main.bundleIdentifier == "net.iodine2.ararat.preview",
              Bundle.main.object(forInfoDictionaryKey: "AraratUpdateChannel") as? String == "preview",
              Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") as? String == "http://localhost:8765/appcast.xml",
              UserDefaults.standard.object(forKey: "SUFeedURL") == nil,
              build == "1000" || build == "1001"
        else { fatalError("ARARAT_SPARKLE_VM_ONLY requires the guest Preview fixture") }

        let arguments = ["--use-mock-keychain", "--user-data-dir=\(root.path)/profile",
                         "--ararat-db=\(root.path)/workspace.sqlite"]
        if build == "1001" {
            guard FileManager.default.fileExists(atPath: root.appendingPathComponent("relaunch").path)
            else { exit(2) }
            if CommandLine.arguments.count == 1 {
                let executable = app.appendingPathComponent("Contents/MacOS/Ararat").path
                var argv = ([executable] + arguments).map { strdup($0) } + [nil]
                execv(executable, &argv)
                exit(2)
            }
        }
        guard CommandLine.arguments.dropFirst().elementsEqual(arguments) else { exit(2) }
        UserDefaults.standard.set(build == "1000", forKey: "SUEnableAutomaticChecks")
        UserDefaults.standard.set(true, forKey: "SUAutomaticallyUpdate")
        UserDefaults.standard.set(Date.distantPast, forKey: "SULastCheckTime")
    }

    static func record(_ stage: String) {
        try! "\(build) \(getpid()) \(app.path)\n".write(to: root.appendingPathComponent(stage),
                                                      atomically: true, encoding: .utf8)
    }

    static func finish() {
        DispatchQueue.main.async {
            guard let symbol = dlsym(Launcher.handle, "AraratFinishSliceCheck") else { exit(2) }
            unsafeBitCast(symbol, to: (@convention(c) (Bool) -> Void).self)(true)
        }
    }

    static func failed(_ error: NSError) {
        if error.domain == SUSparkleErrorDomain, error.code == Int(SUError.appcastParseError.rawValue),
           let cause = error.userInfo[NSUnderlyingErrorKey] as? NSError,
           cause.domain == SUSparkleErrorDomain, cause.code == Int(SUError.validationError.rawValue) {
            record("invalid-signature")
        } else {
            FileHandle.standardError.write(Data("\(error)\n".utf8))
            record("failed")
        }
        finish()
    }
}
#endif
