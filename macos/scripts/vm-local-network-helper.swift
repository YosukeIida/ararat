import AppKit
import ApplicationServices

private let notificationCenterID = "com.apple.UserNotificationCenter"
private let araratID = "net.iodine2.ararat"

private func guestAlert(in windows: [[String: Any]]) -> String? {
    let alertOwners = ["UserNotificationCenter", "Install Command Line Developer", "CoreServicesUIAgent"]
    for window in windows {
        guard let owner = window[kCGWindowOwnerName as String] as? String,
              alertOwners.contains(where: owner.hasPrefix) else { continue }
        let title = window[kCGWindowName as String] as? String
        return "\(owner) (title: \(title.flatMap { $0.isEmpty ? nil : $0 } ?? "unavailable"))"
    }
    return nil
}

private func normalized(_ text: String) -> String {
    text
        .replacingOccurrences(of: "“", with: "\"")
        .replacingOccurrences(of: "”", with: "\"")
        .replacingOccurrences(of: "’", with: "'")
        .split(whereSeparator: \.isWhitespace)
        .joined(separator: " ")
}

private func isAraratPrompt(_ text: String) -> Bool {
    // shortcut: matches the English guest prompt, add localized titles if the test VM language changes.
    normalized(text) == #"Allow "Ararat" to find devices on local networks?"#
}

private func attribute(_ name: String, of element: AXUIElement) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else {
        return nil
    }
    return value
}

private func elements(_ name: String, of element: AXUIElement) -> [AXUIElement] {
    attribute(name, of: element) as? [AXUIElement] ?? []
}

private func alertContents(_ element: AXUIElement, depth: Int = 0) -> [AXUIElement] {
    guard depth < 8 else { return [] }
    return [element] + elements(kAXChildrenAttribute, of: element).flatMap {
        alertContents($0, depth: depth + 1)
    }
}

#if ARARAT_SPARKLE_VM
@main
struct UpdateAlert {
    static func prompt(_ text: [String]) -> String {
        text.contains { normalized($0) == #"Allow "Ararat Preview" to find devices on local networks?"# }
            ? "preview-local-network" : "unknown"
    }

    @MainActor
    static func main() {
        if CommandLine.arguments.dropFirst().elementsEqual(["--self-test"]) {
            precondition(prompt(["Allow “Ararat Preview” to find devices on\nlocal networks?"]) == "preview-local-network")
            precondition(prompt([]) == "unknown")
            precondition(prompt(["Allow “Ararat” to find devices on local networks?"]) == "unknown")
            precondition(prompt(["Allow “Ararat Preview” to send notifications?"]) == "unknown")
            return
        }
        var guest: Int32 = 0
        var size = MemoryLayout.size(ofValue: guest)
        guard sysctlbyname("kern.hv_vmm_present", &guest, &size, nil, 0) == 0, guest == 1 else { exit(2) }
        let front = NSWorkspace.shared.frontmostApplication
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
            as? [[String: Any]]
        let trusted = AXIsProcessTrusted()
        print("front=\(front?.bundleIdentifier ?? "-") frontPID=\(front?.processIdentifier ?? -1) ax=\(trusted) windowList=\(windows != nil)")
        for owner in NSRunningApplication.runningApplications(withBundleIdentifier: notificationCenterID) {
            let pid = owner.processIdentifier
            var text: [String] = []
            for window in windows ?? [] where window[kCGWindowOwnerPID as String] as? pid_t == pid {
                let title = window[kCGWindowName as String] as? String
                if let title { text.append(title) }
                let layer = window[kCGWindowLayer as String] as? Int
                let bounds = window[kCGWindowBounds as String] as? [String: NSNumber]
                print("pid=\(pid) layer=\(layer ?? -1) bounds=\(bounds ?? [:]) title=\(title?.debugDescription ?? "unknown")")
            }
            if trusted {
                let app = AXUIElementCreateApplication(pid)
                AXUIElementSetMessagingTimeout(app, 0.5)
                for window in elements(kAXWindowsAttribute, of: app) {
                    for element in alertContents(window) {
                        guard let role = attribute(kAXRoleAttribute, of: element) as? String,
                              role == kAXStaticTextRole || role == kAXButtonRole || role == kAXWindowRole else { continue }
                        for name in [kAXTitleAttribute, kAXValueAttribute, kAXDescriptionAttribute] {
                            if let value = attribute(name, of: element) as? String, !value.isEmpty {
                                print("pid=\(pid) \(role) \(name)=\(value.debugDescription)")
                                text.append(value)
                            }
                        }
                    }
                }
            }
            if front?.processIdentifier == pid {
                print("UserNotificationCenter pid=\(pid) prompt=\(prompt(text))")
            }
        }
    }
}
#else
private func denyButtons() -> [AXUIElement] {
    NSRunningApplication.runningApplications(withBundleIdentifier: notificationCenterID).flatMap { owner in
        let application = AXUIElementCreateApplication(owner.processIdentifier)
        AXUIElementSetMessagingTimeout(application, 0.5)
        return elements(kAXWindowsAttribute, of: application).flatMap { window -> [AXUIElement] in
            let contents = alertContents(window)
            let isAraratAlert = contents.contains { element in
                [kAXTitleAttribute, kAXValueAttribute, kAXDescriptionAttribute].contains { name in
                    guard let text = attribute(name, of: element) as? String else { return false }
                    return isAraratPrompt(text)
                }
            }
            guard isAraratAlert else { return [] }
            return contents.filter { element in
                guard attribute(kAXRoleAttribute, of: element) as? String == kAXButtonRole,
                      let title = attribute(kAXTitleAttribute, of: element) as? String else { return false }
                return normalized(title) == "Don't Allow"
            }
        }
    }
}

private struct SetupFailure: Error {
    let message: String

    init(_ message: String) {
        self.message = message
    }
}

private func trace(_ event: String, in scratch: URL) {
    let path = scratch.appendingPathComponent("timeline").path
    let fd = open(path, O_WRONLY | O_APPEND)
    guard fd >= 0 else { return }
    defer { close(fd) }
    let time = String(format: "%.6f", locale: Locale(identifier: "en_US_POSIX"), Date().timeIntervalSince1970)
    let line = Data("\(time) \(event) helper_pid=\(getpid())\n".utf8)
    _ = line.withUnsafeBytes { write(fd, $0.baseAddress, $0.count) }
}

@main
struct LocalNetworkSetup {
    @MainActor
    static func main() async {
        let arguments = Array(CommandLine.arguments.dropFirst())
        if arguments.elementsEqual(["--self-test"]) {
            precondition(isAraratPrompt("Allow “Ararat” to find devices on\nlocal networks?"))
            precondition(!isAraratPrompt("Allow “sshd-session” to find devices on local networks?"))
            precondition(!isAraratPrompt("Allow “Ararat Preview” to find devices on local networks?"))
            precondition(normalized("Don’t Allow") == "Don't Allow")
            let owner = kCGWindowOwnerName as String
            let title = kCGWindowName as String
            precondition(guestAlert(in: [[owner: "Finder"]]) == nil)
            precondition(guestAlert(in: [[owner: "UserNotificationCenter"]]) ==
                "UserNotificationCenter (title: unavailable)")
            precondition(guestAlert(in: [[owner: "UserNotificationCenter", title: "Local Network"]]) ==
                "UserNotificationCenter (title: Local Network)")
            precondition(guestAlert(in: [[owner: "CoreServicesUIAgent"]]) != nil)
            return
        }
        guard arguments.count >= 2 else {
            FileHandle.standardError.write(Data("Expected the helper mode and diagnostics directory.\n".utf8))
            exit(2)
        }
        let scratch = URL(fileURLWithPath: arguments[1], isDirectory: true)
        trace("helper-main mode=\(arguments[0])", in: scratch)
        do {
            try await run(arguments, scratch: scratch)
            trace("helper-exit status=0", in: scratch)
        } catch {
            let message = (error as? SetupFailure)?.message ?? error.localizedDescription
            FileHandle.standardError.write(Data((message + "\n").utf8))
            trace("helper-exit status=1", in: scratch)
            exit(1)
        }
    }

    @MainActor
    private static func run(_ arguments: [String], scratch: URL) async throws {
        var inVM: Int32 = 0
        var size = MemoryLayout.size(ofValue: inVM)
        guard sysctlbyname("kern.hv_vmm_present", &inVM, &size, nil, 0) == 0, inVM == 1 else {
            throw SetupFailure("Run Local Network setup in the test VM.")
        }
        if arguments[0] == "--check-alerts", arguments.count == 2 {
            guard let windows = CGWindowListCopyWindowInfo(
                [.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID
            ) as? [[String: Any]] else {
                throw SetupFailure("Could not inspect the guest’s on-screen windows.")
            }
            if let alert = guestAlert(in: windows) {
                throw SetupFailure("Local Network gate failed: on-screen alert owned by \(alert). Dismiss it in the guest console.")
            }
            print("No on-screen system alert")
            return
        }
        guard arguments[0] == "--probe", arguments.count == 8,
              let searchSeconds = Int(arguments[4]), searchSeconds > 0,
              let dismissSeconds = Int(arguments[5]), dismissSeconds > 0,
              let quitSeconds = Int(arguments[6]), quitSeconds > 0,
              let killSeconds = Int(arguments[7]), killSeconds > 0 else {
            throw SetupFailure("Expected the staged Ararat app, the guest gateway URL, and four positive phase budgets.")
        }
        guard AXIsProcessTrusted() else {
            throw SetupFailure("Enable Ararat VM Local Network Setup in System Settings → Privacy & Security → Accessibility.")
        }

        let app = URL(fileURLWithPath: arguments[2])
        guard Bundle(url: app)?.bundleIdentifier == araratID else {
            throw SetupFailure("Expected the dev test bundle \(araratID).")
        }
        guard NSRunningApplication.runningApplications(withBundleIdentifier: araratID).isEmpty else {
            throw SetupFailure("Quit the existing Ararat instance before Local Network setup.")
        }

        let configuration = NSWorkspace.OpenConfiguration()
        configuration.createsNewApplicationInstance = true
        configuration.environment = [
            "TMPDIR": NSTemporaryDirectory(),
            "CFFIXED_USER_HOME": scratch.appendingPathComponent("home").path,
        ]
        configuration.arguments = [
            "--use-mock-keychain", "--disable-background-networking", "--disable-features=SystemNotifications",
            "--user-data-dir=\(scratch.appendingPathComponent("profile").path)",
            "--ararat-db=\(scratch.appendingPathComponent("db.sqlite").path)", arguments[3],
        ]

        let browser: NSRunningApplication
        trace("openApplication-start", in: scratch)
        do {
            browser = try await NSWorkspace.shared.openApplication(at: app, configuration: configuration)
        } catch {
            trace("openApplication-return status=error", in: scratch)
            throw SetupFailure("Could not launch the staged Ararat app: \(error)")
        }
        let browserPID = browser.processIdentifier
        trace("openApplication-return browser_pid=\(browserPID)", in: scratch)

        let clock = ContinuousClock()
        let deadline = clock.now.advanced(by: .seconds(searchSeconds))
        let decision = scratch.appendingPathComponent("probe-decided").path
        var pressed = false
        var decided = false
        var problem: String?
        while clock.now < deadline, !browser.isTerminated {
            let buttons = denyButtons()
            if buttons.count > 1 {
                problem = "Found multiple matching Local Network buttons."
                break
            }
            if let button = buttons.first {
                let result = AXUIElementPerformAction(button, kAXPressAction as CFString)
                pressed = result == .success
                if !pressed {
                    problem = "Could not deny Ararat Local Network access (AX error \(result.rawValue))."
                }
                break
            }
            if FileManager.default.fileExists(atPath: decision) {
                decided = true
                break
            }
            try? await Task.sleep(for: .milliseconds(250))
        }
        let searchResult = if problem != nil {
            "error"
        } else if pressed {
            "denied"
        } else if decided {
            "probe-decided"
        } else if browser.isTerminated {
            "browser-exited"
        } else {
            "deadline"
        }
        trace("search-end reason=\(searchResult) browser_pid=\(browserPID)", in: scratch)

        if pressed {
            let dismissDeadline = clock.now.advanced(by: .seconds(dismissSeconds))
            while !denyButtons().isEmpty, clock.now < dismissDeadline {
                try? await Task.sleep(for: .milliseconds(100))
            }
            pressed = denyButtons().isEmpty
            trace("dismiss-end dismissed=\(pressed)", in: scratch)
            if !pressed {
                problem = "The Ararat Local Network alert remained open after Don't Allow."
            }
        }

        if !browser.isTerminated {
            trace("quit-start browser_pid=\(browserPID)", in: scratch)
            browser.terminate()
            let quitDeadline = clock.now.advanced(by: .seconds(quitSeconds))
            while !browser.isTerminated, clock.now < quitDeadline {
                try? await Task.sleep(for: .milliseconds(100))
            }
            if !browser.isTerminated {
                trace("kill-start browser_pid=\(browserPID)", in: scratch)
                browser.forceTerminate()
                let forceDeadline = clock.now.advanced(by: .seconds(killSeconds))
                while !browser.isTerminated, clock.now < forceDeadline {
                    try? await Task.sleep(for: .milliseconds(100))
                }
            }
            guard browser.isTerminated else {
                trace("quit-end browser_pid=\(browserPID) terminated=false", in: scratch)
                throw SetupFailure("The setup instance of Ararat did not quit.")
            }
            trace("quit-end browser_pid=\(browserPID) terminated=true", in: scratch)
        }
        if let problem { throw SetupFailure(problem) }
        print(pressed ? "denied" : "no-alert")
    }
}
#endif
