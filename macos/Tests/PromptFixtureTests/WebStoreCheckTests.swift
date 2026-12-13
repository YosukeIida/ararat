import AppKit
import Testing
@testable import Ararat

@Test @MainActor
func postInstallGuidanceRequiresExactStaticTextInTheDialog() {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 280, height: 140),
                          styleMask: [.titled], backing: .buffered, defer: false)
    let message = "Find it in Site controls."
    let label = NSTextField(labelWithString: "Find it in Site Controls.")
    let button = NSButton(title: message, target: nil, action: nil)
    window.contentView = NSStackView(views: [button, label])
    #expect(!WebStoreCheck.hasPostInstallText(in: window))
    label.stringValue = message
    #expect(WebStoreCheck.hasPostInstallText(in: window))
    label.stringValue = "Manage shortcuts"
    #expect(!WebStoreCheck.hasPostInstallText(in: window))
}
