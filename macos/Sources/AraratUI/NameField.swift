import AppKit
import SwiftUI

private final class NameEditor: NSTextView {
    override func shouldChangeText(inRanges ranges: [NSValue], replacementStrings strings: [String]?) -> Bool {
        guard let strings, ranges.count == 1, strings.count == 1, let input = strings.first, !input.isEmpty else {
            return super.shouldChangeText(inRanges: ranges, replacementStrings: strings)
        }
        let range = ranges[0].rangeValue
        let remaining = 4096 - (string as NSString).replacingCharacters(in: range, with: "").utf8.count
        guard input.utf8.count > remaining else {
            return super.shouldChangeText(inRanges: ranges, replacementStrings: strings)
        }
        var end = input.startIndex
        let limit = input.utf8.prefix(max(0, remaining)).endIndex
        while end < limit {
            let next = input.index(after: end)
            if next > limit { break }
            end = next
        }
        if end != input.startIndex { insertText(String(input[..<end]), replacementRange: range) }
        return false
    }
}

private final class NameCell: NSTextFieldCell {
    private let editor = NameEditor()

    override func fieldEditor(for controlView: NSView) -> NSTextView? {
        editor.isFieldEditor = true
        return editor
    }
}

class NameField: NSTextField {
    override init(frame: NSRect) {
        super.init(frame: frame)
        cell = NameCell(textCell: "")
        isEditable = true
        isSelectable = true
        isBezeled = true
        drawsBackground = true
        cell?.isScrollable = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
}

struct SettingsNameField: NSViewRepresentable {
    let label: String
    @Binding var text: String
    var submitOnEnd = false
    var submit: ((String) -> Void)?

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeNSView(context: Context) -> NameField {
        let field = NameField()
        field.placeholderString = label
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
            if let field = notification.object as? NSTextField { binding?.wrappedValue = field.stringValue }
        }

        @objc func save(_ field: NSTextField) { submit?(field.stringValue) }
    }
}
