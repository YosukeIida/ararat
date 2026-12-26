import AppKit
import SwiftUI

final class NameFormatter: Formatter {
    static let limit = 4096

    override func string(for value: Any?) -> String? { value as? String }

    override func getObjectValue(_ value: AutoreleasingUnsafeMutablePointer<AnyObject?>?, for string: String,
                                 errorDescription: AutoreleasingUnsafeMutablePointer<NSString?>?) -> Bool {
        value?.pointee = string as NSString
        return true
    }

    override func isPartialStringValid(_ partial: AutoreleasingUnsafeMutablePointer<NSString>,
                                       proposedSelectedRange selection: NSRangePointer?,
                                       originalString original: String, originalSelectedRange previous: NSRange,
                                       errorDescription: AutoreleasingUnsafeMutablePointer<NSString?>?) -> Bool {
        let text = partial.pointee as String
        let excess = text.utf8.count - Self.limit
        guard excess > 0, text.utf8.count > original.utf8.count else { return true }
        let inserted = selection?.pointee.location ?? partial.pointee.length
        let head = partial.pointee.substring(to: inserted), tail = partial.pointee.substring(from: inserted)
        let room = max(0, Self.limit - tail.utf8.count)
        var kept = head.utf8.prefix(room).endIndex
        while kept > head.startIndex, head.rangeOfComposedCharacterSequence(at: kept).lowerBound != kept {
            kept = head.rangeOfComposedCharacterSequence(at: kept).lowerBound
        }
        let start = String(head[..<kept])
        partial.pointee = (start + tail) as NSString
        selection?.pointee = NSRange(location: (start as NSString).length, length: 0)
        return false
    }
}

class NameField: NSTextField {
    override init(frame: NSRect) {
        super.init(frame: frame)
        formatter = NameFormatter()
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
            if let field = notification.object as? NSTextField { binding?.wrappedValue = field.stringValue }
        }

        @objc func save(_ field: NSTextField) { submit?(field.stringValue) }
    }
}
