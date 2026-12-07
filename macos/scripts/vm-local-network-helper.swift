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

private func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

@main
struct LocalNetworkSetup {
    @MainActor
    static func main() async {
        let arguments = CommandLine.arguments.dropFirst()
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

        var inVM: Int32 = 0
        var size = MemoryLayout.size(ofValue: inVM)
        guard sysctlbyname("kern.hv_vmm_present", &inVM, &size, nil, 0) == 0, inVM == 1 else {
            fail("Run Local Network setup in the test VM.")
        }
        if arguments.elementsEqual(["--check-alerts"]) {
            guard let windows = CGWindowListCopyWindowInfo(
                [.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID
            ) as? [[String: Any]] else {
                fail("Could not inspect the guest’s on-screen windows.")
            }
            if let alert = guestAlert(in: windows) {
                fail("Local Network gate failed: on-screen alert owned by \(alert). Dismiss it in the guest console.")
            }
            print("No on-screen system alert")
            return
        }
        guard AXIsProcessTrusted() else {
            fail("Enable Ararat VM Local Network Setup in System Settings → Privacy & Security → Accessibility.")
        }
        guard arguments.count == 3 else {
            fail("Expected the staged Ararat app, a scratch directory, and the guest gateway URL.")
        }

        let app = URL(fileURLWithPath: arguments[1])
        let scratch = URL(fileURLWithPath: arguments[2])
        guard Bundle(url: app)?.bundleIdentifier == araratID else {
            fail("Expected the dev test bundle \(araratID).")
        }
        guard NSRunningApplication.runningApplications(withBundleIdentifier: araratID).isEmpty else {
            fail("Quit the existing Ararat instance before Local Network setup.")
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
        do {
            browser = try await NSWorkspace.shared.openApplication(at: app, configuration: configuration)
        } catch {
            fail("Could not launch the staged Ararat app: \(error)")
        }

        let clock = ContinuousClock()
        let deadline = clock.now.advanced(by: .seconds(25))
        var pressed = false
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
            try? await Task.sleep(for: .milliseconds(250))
        }

        if pressed {
            let dismissDeadline = clock.now.advanced(by: .seconds(5))
            while !denyButtons().isEmpty, clock.now < dismissDeadline {
                try? await Task.sleep(for: .milliseconds(100))
            }
            pressed = denyButtons().isEmpty
            if !pressed {
                problem = "The Ararat Local Network alert remained open after Don't Allow."
            }
        }

        if !browser.isTerminated {
            browser.terminate()
            let quitDeadline = clock.now.advanced(by: .seconds(5))
            while !browser.isTerminated, clock.now < quitDeadline {
                try? await Task.sleep(for: .milliseconds(100))
            }
            if !browser.isTerminated {
                browser.forceTerminate()
                let forceDeadline = clock.now.advanced(by: .seconds(5))
                while !browser.isTerminated, clock.now < forceDeadline {
                    try? await Task.sleep(for: .milliseconds(100))
                }
            }
            guard browser.isTerminated else {
                fail("The setup instance of Ararat did not quit.")
            }
        }
        if let problem { fail(problem) }
        print(pressed ? "denied" : "no-alert")
    }
}
