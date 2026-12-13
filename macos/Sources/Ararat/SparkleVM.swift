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
    static let leave = stay && FileManager.default.fileExists(atPath: root.appendingPathComponent("leave").path)
    @MainActor private static var events = ""

    @MainActor private final class QuitDispatch: NSObject {
        let item: NSMenuItem
        var actions: [String] = []

        init(_ item: NSMenuItem) { self.item = item }

        @objc func observe(_ notification: Notification) {
            guard let sender = notification.userInfo?["MenuItem"] as? NSMenuItem,
                  sender === item else { actions.append("unknown"); return }
            if notification.name == NSMenu.didSendActionNotification {
                actions.append(sender.action == NSSelectorFromString("cr_executeDummyCommand:") ? "didSend" : "unknown")
            } else if sender.action == #selector(NSApplication.terminate(_:)) {
                actions.append("terminate")
            } else if sender.action == NSSelectorFromString("cr_executeDummyCommand:") {
                actions.append("flash")
            } else {
                actions.append("unknown")
            }
        }

        var path: String {
            switch actions {
            case ["flash", "didSend"]: return "cmd-q chromium flash didSend"
            case ["terminate"]: return "cmd-q menu terminate"
            default: return "cmd-q unknown"
            }
        }
    }

    @MainActor private static var dispatch: QuitDispatch?

    @MainActor static func trace(_ event: String) {
        guard stay else { return }
        if event.hasPrefix("quit ") {
            if let dispatch {
                NotificationCenter.default.removeObserver(dispatch)
                trace(dispatch.path)
            }
            let expected = events.contains("cmd-q\n") ? 1 : 0
            if events.split(separator: "\n").filter({ $0.hasPrefix("quit ") }).count != expected {
                record("failed")
            }
        }
        if event.hasPrefix("cmd-q") || ["will-relaunch", "dispatched", "alive", "leave"].contains(event) {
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
        var original: (any ARTabAPI)?
        var live = ""
        let deadline = ProcessInfo.processInfo.systemUptime + 150
        var previous = ""
        var activation: Process?
        func log(_ message: String, at date: Date = .now) {
            let time = date.ISO8601Format(.init(includingFractionalSeconds: true))
            FileHandle.standardError.write(Data("\(time) pid=\(getpid()) \(message)\n".utf8))
        }
        @MainActor func tick(_ timer: Timer) {
            let sampled = Date.now
            let modal = NSApp.modalWindow
            let trying = host.checkTryingToQuit()
            let closing = host.isClosingAll()
            let tabs = host.tabs()
            let page = tabs.first as? any ARTabAPI
            let ready = runtime.host === host && tabs.count == 1 && page != nil && host.activeItemId() == page?.itemId &&
                page?.url == url && page?.isLoading == false && (page?.navigationCount ?? 0) > 0
            let armed = ready && original === page && page?.liveId == live && page?.checkHasBeforeUnload() == true
            if ProcessInfo.processInfo.systemUptime >= deadline {
                timer.invalidate()
                log("blocked \(previous)")
                trace("blocked \(phase)")
                record(phase == .recovering ? "timed-out" : "failed")
                return
            }
            var state = "\(phase) hostSame=\(runtime.host === host) live=\(page?.liveId ?? "-") ready=\(ready) armed=\(armed) modal=\(modal != nil) pending=\(runtime.quitConfirmation.isPending) trying=\(trying) closing=\(closing)"
            var gate = "page"
            let window = host.window()
            let front = NSWorkspace.shared.frontmostApplication
            let usable = runtime.hasUsableHost
            let active = NSApp.isActive
            let key = window.isKeyWindow
            let visible = window.isVisible
            state += " usable=\(usable) active=\(active) appKey=\(NSApp.keyWindow?.windowNumber ?? -1)"
            state += " host=\(window.windowNumber) hostKey=\(key) hostVisible=\(visible)"
            state += " front=\(front?.bundleIdentifier ?? "-") frontPID=\(front?.processIdentifier ?? -1)"
            defer {
                state += " gate=\(gate)"
                if state != previous {
                    log(state, at: sampled)
                    previous = state
                }
            }
            guard ready, let tab = page else { return }
            if phase == .loading {
                original = tab
                live = tab.liveId
                tab.prepareCheckBeforeUnload()
                phase = .arming
                return
            }
            gate = "same-tab"
            guard original === tab, tab.liveId == live, !live.isEmpty else { return }
            gate = "quit-panel"
            guard !runtime.quitConfirmation.isPending else { return }
            gate = "idle-armed"
            let idle = modal == nil && usable && !trying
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
                let steps = events.split(separator: "\n").filter { !$0.hasPrefix("cycle-finished ") }
                if phase == .manual, steps.suffix(2).elementsEqual(["quit local sparkle", "dispatched"]) {
                    timer.invalidate()
                    trace("bypassed")
                    record("failed")
                    return
                }
                guard phase == .installer || leave else { return }
                let attempt: [Substring] = phase == .installer ? ["will-relaunch", "quit local sparkle"] : ["panel", "accepted"]
                state += " steps=\(steps.suffix(2))"
                func buttons(_ view: NSView) -> [NSButton] {
                    (view as? NSButton).map { [$0] } ?? view.subviews.flatMap(buttons)
                }
                let all = modal?.contentView.map(buttons) ?? []
                if let modal {
                    state += " window=\(type(of: modal))#\(modal.windowNumber) visible=\(modal.isVisible) key=\(modal.isKeyWindow)"
                    for button in all {
                        state += " \(type(of: button)) title=\(button.title.debugDescription) key=\(button.keyEquivalent.debugDescription) enabled=\(button.isEnabled) hidden=\(button.isHiddenOrHasHiddenAncestor)"
                    }
                }
                gate = "attempt"
                guard steps.suffix(2).elementsEqual(attempt) else { return }
                gate = "closing"
                guard trying, closing else { return }
                gate = "visible-modal"
                guard let modal, modal !== host.window(), modal.isVisible else { return }
                gate = "content"
                guard modal.contentView != nil else { return }
                let actions = all.filter { $0.isEnabled && !$0.isHiddenOrHasHiddenAncestor }
                gate = "buttons"
                guard actions.count == 2 else { return }
                gate = "leave"
                guard let leaveButton = actions.first(where: { $0.title == "Leave" }) else { return }
                gate = "cancel"
                guard let cancel = actions.first(where: { $0.title == "Cancel" && $0.keyEquivalent == "\u{1b}" }) else { return }
                if phase == .manual {
                    gate = "leave-page"
                    timer.invalidate()
                    trace("leave")
                    leaveButton.performClick(nil)
                    return
                }
                gate = "stay"
                phase = .recovering
                cancel.performClick(nil)
                trace("stay")
            case .recovering:
                let warn = adapter.session.queue.sync { adapter.session.store?.settings().warnBeforeQuitting }
                let quit = NSApp.mainMenu?.items.compactMap { $0.submenu?.item(withTag: 34031) }.first
                state += " warn=\(warn.map(String.init) ?? "nil") menu=\(quit?.menu != nil) action=\(quit?.action.map(NSStringFromSelector) ?? "-")"
                state += " enabled=\(quit?.isEnabled == true) shortcut=\(quit?.keyEquivalent.debugDescription ?? "-") modifiers=\(quit?.keyEquivalentModifierMask.rawValue ?? 0)"
                gate = "modal"
                guard modal == nil else { return }
                gate = "usable"
                guard usable else { return }
                gate = "trying"
                guard !trying else { return }
                gate = "armed"
                guard armed else { return }
                gate = "activation"
                if activation == nil && (!active || front?.processIdentifier != getpid()) {
                    let helper = Process()
                    helper.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
                    helper.arguments = ["-l", "JavaScript", "-e", """
                        ObjC.import("AppKit")
                        const target = $.NSRunningApplication.runningApplicationWithProcessIdentifier(\(getpid()))
                        if (ObjC.unwrap(target.bundleIdentifier) !== "net.iodine2.ararat.preview" ||
                            !target.activateWithOptions(0)) throw Error("Preview activation failed")
                        """]
                    activation = helper
                    do {
                        try helper.run()
                    } catch {
                        log("activation failed: \(error)")
                        timer.invalidate()
                        record("failed")
                    }
                    return
                }
                if let activation {
                    guard !activation.isRunning else { return }
                    state += " activationStatus=\(activation.terminationStatus)"
                }
                if !key || !visible { window.makeKeyAndOrderFront(nil) }
                gate = "active"
                guard active else { return }
                gate = "frontmost"
                guard front?.processIdentifier == getpid() else { return }
                gate = "key"
                guard key else { return }
                gate = "visible"
                guard visible else { return }
                gate = "warn"
                guard warn == true else { return }
                gate = "menu"
                guard let item = quit, let menu = item.menu else { return }
                gate = "action"
                guard item.action == #selector(NSApplication.terminate(_:)) else { return }
                gate = "shortcut"
                guard item.keyEquivalent == "q", item.keyEquivalentModifierMask == .command else { return }
                gate = "dispatch"
                let observer = QuitDispatch(item)
                dispatch = observer
                for name in [NSMenu.willSendActionNotification, NSMenu.didSendActionNotification] {
                    NotificationCenter.default.addObserver(observer, selector: #selector(QuitDispatch.observe),
                                                           name: name, object: menu)
                }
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
        if FileManager.default.fileExists(atPath: root.appendingPathComponent("leave").path),
           FileManager.default.fileExists(atPath: root.appendingPathComponent("relaunch").path) {
            record("restart")
            if build == "1000" { exit(0) }
        }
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
