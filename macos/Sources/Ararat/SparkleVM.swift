#if ARARAT_SPARKLE_VM && DEBUG
import Darwin
import Foundation
import Sparkle

enum SparkleVM {
    static let app = Bundle.main.bundleURL.resolvingSymlinksInPath()
    static let root = app.deletingLastPathComponent()
    static let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? ""
    @MainActor static var requestedRestart = false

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
