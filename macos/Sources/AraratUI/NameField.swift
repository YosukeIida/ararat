import AppKit
import SwiftUI

extension NSTextField {
    func setPrompt(_ title: String) {
        placeholderAttributedString = NSAttributedString(string: title, attributes: [
            .foregroundColor: NSColor(SettingsColor.searchPrompt),
        ])
    }
}

class NameField: NSTextField {
    private static let limit = 4096

    var nameForSaving: String {
        let text = stringValue
        return text.utf8.count <= Self.limit ? text : prefix(text, fitting: Self.limit)
    }

    private func prefix(_ text: String, fitting bytes: Int) -> String {
        var remaining = bytes
        return String(text.prefix { character in
            remaining -= character.utf8.count
            return remaining >= 0
        })
    }

    @objc(textView:shouldChangeTextInRange:replacementString:)
    func textView(_ editor: NSTextView, shouldChangeTextIn range: NSRange, replacementString: String?) -> Bool {
        guard let replacementString, !replacementString.isEmpty, !editor.hasMarkedText() else { return true }
        let current = editor.string
        let replaced = (current as NSString).substring(with: range).utf8.count
        let room = Self.limit - current.utf8.count + replaced
        guard replacementString.utf8.count > room else { return true }
        let kept = prefix(replacementString, fitting: room)
        if !kept.isEmpty { editor.insertText(kept, replacementRange: range) }
        return false
    }
}

struct SettingsNameField: NSViewRepresentable {
    let label: String
    @Binding var text: String
    var submitOnEnd = false
    var submit: ((String) -> Void)?

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeNSView(context: Context) -> NameField {
        let field = NameField()
        field.setPrompt(label)
        field.bezelStyle = .roundedBezel
        field.cell?.isScrollable = true
        field.setAccessibilityLabel(label)
        field.delegate = context.coordinator
        if submit != nil {
            field.target = context.coordinator
            field.action = #selector(Coordinator.save(_:))
            field.cell?.sendsActionOnEndEditing = submitOnEnd
        }
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return field
    }

    func updateNSView(_ field: NameField, context: Context) {
        context.coordinator.binding = $text
        context.coordinator.submit = submit
        field.isEnabled = context.environment.isEnabled
        if field.currentEditor() == nil && field.stringValue != text { field.stringValue = text }
    }

    @MainActor final class Coordinator: NSObject, NSTextFieldDelegate {
        var binding: Binding<String>?
        var submit: ((String) -> Void)?

        func controlTextDidChange(_ notification: Notification) {
            if let field = notification.object as? NameField { binding?.wrappedValue = field.nameForSaving }
        }

        @objc func save(_ field: NameField) { submit?(field.nameForSaving) }
    }
}
