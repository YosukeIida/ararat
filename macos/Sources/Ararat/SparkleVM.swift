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

    @MainActor static func trace(_ event: String) {
        guard stay else { return }
        if event.hasPrefix("quit apple "), events.contains("quit apple ") {
            record("failed")
        }
        events += "\(event)\n"
        try! events.write(to: root.appendingPathComponent("events"), atomically: true, encoding: .utf8)
    }

    @MainActor static func observeStay(_ updates: AppUpdates) async {
        guard let runtime = Launcher.runtime, let host = runtime.host, let adapter = runtime.adapter,
              let space = runtime.snapshot.shownSpaceId else { record("failed"); return }
        let url = "http://127.0.0.1:8765/stay"
        adapter.openCommandURL(url, expectedSpace: space, profile: host.profileDirectory())
        enum Phase { case loading, arming, installer, recovering, manual, settled }
        var phase = Phase.loading
        var live = ""
        let deadline = ProcessInfo.processInfo.systemUptime + 150
        while ProcessInfo.processInfo.systemUptime < deadline {
            try? await Task.sleep(for: .milliseconds(100))
            guard host.tabs().count == 1, let tab = host.tabs().first as? any ARTabAPI,
                  host.activeItemId() == tab.itemId, tab.url == url, !tab.isLoading, tab.navigationCount > 0 else { continue }
            if phase == .loading {
                live = tab.liveId
                tab.prepareCheckBeforeUnload()
                phase = .arming
                continue
            }
            guard tab.liveId == live, tab.checkHasBeforeUnload(), !runtime.quitConfirmation.isPending,
                  NSApp.modalWindow == nil else { continue }
            let idle = runtime.hasUsableHost && !host.checkTryingToQuit()
            switch phase {
            case .loading:
                break
            case .arming:
                guard idle else { continue }
                trace("armed")
                updates.restartToUpdate()
                phase = .installer
            case .installer, .manual:
                guard host.checkTryingToQuit(), host.isClosingAll(), runtime.clickScreenDialog(stay: true) else {
                    if phase == .manual && idle && events.contains("cancelled\n") { phase = .settled }
                    continue
                }
                trace("stay")
                phase = phase == .installer ? .recovering : .settled
            case .recovering:
                guard idle else { continue }
                NSApp.activate()
                host.window().makeKeyAndOrderFront(nil)
                guard NSApp.isActive, host.window().isKeyWindow, host.window().isVisible,
                      adapter.session.queue.sync(execute: { adapter.session.store?.settings().warnBeforeQuitting }) == true
                else { continue }
                trace("survived")
                runtime.sendQuitKey(host)
                phase = .manual
            case .settled:
                guard idle else { continue }
                trace("alive")
                record("observed")
                return
            }
        }
        trace("blocked \(phase)")
        record("failed")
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
