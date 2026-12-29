import AppKit
import AraratKit
import Carbon.HIToolbox

/// The command bar's NSTextField, adapted from Cra's MIT
/// `Sources/Cra/UI/CommandBar/CommandTextField.swift`.
@MainActor
public final class CommandTextField {
    let controller: CommandBarController
    let field: NSTextField
    private let coordinator: Coordinator

    init(controller: CommandBarController) {
        self.controller = controller
        coordinator = Coordinator(controller: controller)
        field = Self.makeField(controller: controller, coordinator: coordinator)
    }

    /// ⌘Return arrives in the key-equivalent pass, before the editor's bindings; CommandBarView
    /// takes it and commits here (U23 D3: no inline completion to accept first).
    func commitReturn(forceNewTab: Bool) {
        controller.commit(forceNewTab: forceNewTab)
    }

    func update() {
        Self.update(field, controller: controller, coordinator: coordinator)
        // The editor settles a turn after the field takes the text.
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            Self.update(self.field, controller: self.controller, coordinator: self.coordinator)
        }
    }

    private static func makeField(controller: CommandBarController, coordinator: Coordinator) -> NSTextField {
        let field = CommandField()
        let cell = CommandFieldCell(textCell: controller.fieldText)
        cell.editor.onMarkedTextChange = { [weak coordinator] text in
            coordinator?.editorTextDidChange(text)
        }
        cell.editor.predictionsAreOff = { [weak controller] in controller?.predictionsAreOff() == true }
        field.cell = cell
        // A fresh NSTextFieldCell is neither editable nor selectable; `NSTextField(string:)`,
        // which this replaced, set both, and the bar's field must take first responder and type.
        field.isEditable = true
        field.isSelectable = true
        field.alignment = .natural
        field.isBordered = false
        field.isBezeled = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.font = .systemFont(ofSize: 20, weight: .regular) // 20 pt regular [Cra, F:35]
        field.setPrompt(controller.placeholder)
        field.delegate = coordinator
        field.lineBreakMode = .byTruncatingTail
        field.cell?.usesSingleLineMode = true
        field.cell?.wraps = false
        field.cell?.isScrollable = true
        field.setAccessibilityLabel("Command bar")
        coordinator.field = field
        return field
    }

    private static func update(_ field: NSTextField, controller: CommandBarController, coordinator coord: Coordinator) {
        if field.placeholderAttributedString?.string != controller.placeholder { field.setPrompt(controller.placeholder) }
        if (field.currentEditor() as? NSTextView)?.hasMarkedText() == true { return }
        if coord.appliedVersion != controller.fieldTextVersion {
            guard let editor = field.currentEditor() else { return }
            coord.appliedVersion = controller.fieldTextVersion
            coord.suppressChange = true
            field.stringValue = controller.fieldText
            coord.suppressChange = false
            let selected = controller.fieldTextSelected
            if selected { editor.selectAll(nil) } else { editor.selectedRange = NSRange(location: (field.stringValue as NSString).length, length: 0) }
        }
        if coord.appliedPreview != controller.previewVersion {
            coord.appliedPreview = controller.previewVersion
            coord.showPreview(controller.previewText)
        }
    }

    @MainActor
    final class Coordinator: NSObject, NSTextFieldDelegate {
        let controller: CommandBarController
        weak var field: NSTextField?
        var appliedVersion = 0
        var appliedPreview = 0
        var suppressChange = false

        init(controller: CommandBarController) { self.controller = controller }

        /// Show the arrowed-to row's text, or restore what was typed.
        func showPreview(_ text: String?) {
            guard let field else { return }
            let shown = text ?? controller.query
            suppressChange = true
            field.stringValue = shown
            field.currentEditor()?.selectedRange = NSRange(location: (shown as NSString).length, length: 0)
            suppressChange = false
        }

        func controlTextDidChange(_ obj: Notification) {
            guard let field else { return }
            editorTextDidChange((field.currentEditor() as? NSTextView)?.string ?? field.stringValue)
        }

        func editorTextDidChange(_ text: String) {
            guard !suppressChange, controller.isOpen,
                  controller.previewText != nil || !controller.query.utf16.elementsEqual(text.utf16) else { return }
            controller.update(query: text)
        }

        func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            if CommandFieldEditor.isCompositionCommand(selector, in: textView) { return false }
            switch selector {
            case #selector(NSResponder.moveDown(_:)):
                controller.moveSelection(by: 1); return true
            case #selector(NSResponder.moveUp(_:)):
                controller.moveSelection(by: -1); return true
            case #selector(NSResponder.insertNewline(_:)):
                // ⌘Return arrives in the key-equivalent pass (CommandBarView takes it) and
                // shares the same step; nothing is written twice.
                controller.commit(forceNewTab: NSApp.currentEvent?.modifierFlags.contains(.command) ?? false)
                return true
            case #selector(NSResponder.cancelOperation(_:)):
                controller.close()
                return true
            case #selector(NSResponder.insertTab(_:)):
                // Tab no longer accepts a completion (U23 D3); it stays in the field.
                return true
            default:
                return false
            }
        }
    }
}

@MainActor
private final class CommandField: NSTextField {
    override func setAccessibilityValue(_ value: Any?) {
        guard let text = value as? String else { return }
        stringValue = text
        (delegate as? CommandTextField.Coordinator)?.editorTextDidChange(text)
    }

    override func accessibilityPerformConfirm() -> Bool {
        guard let controller = (delegate as? CommandTextField.Coordinator)?.controller,
              controller.isOpen, (currentEditor() as? NSTextView)?.hasMarkedText() != true else { return false }
        controller.commit(forceNewTab: false)
        return true
    }
}

@MainActor
final class CommandFieldCell: NSTextFieldCell {
    let editor = CommandFieldEditor()

    override func fieldEditor(for controlView: NSView) -> NSTextView? {
        editor.isFieldEditor = true
        return editor
    }
}

@MainActor
func japanesePredictionsAreOff(source: String? = currentInputMethod(),
                               settings: String = "com.apple.inputmethod.Kotoeri") -> Bool {
    guard source?.hasPrefix("com.apple.inputmethod.Kotoeri.") == true else { return false }
    CFPreferencesAppSynchronize(settings as CFString)
    return CFPreferencesCopyAppValue("JIMPrefPredictiveCandidateKey" as CFString, settings as CFString) as? Bool == false
}

@MainActor
private func currentInputMethod() -> String? {
    guard let source = TISCopyCurrentKeyboardInputSource()?.takeRetainedValue(),
          let bundle = TISGetInputSourceProperty(source, kTISPropertyBundleID) else { return nil }
    return Unmanaged<CFString>.fromOpaque(bundle).takeUnretainedValue() as String
}

@MainActor
final class CommandFieldEditor: NSTextView {
    var onMarkedTextChange: ((String) -> Void)?
    var predictionsAreOff: () -> Bool = { false }
    var wasMarkedBeforeKeyDown = false
    private var unconverted = false

    override func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        unconverted = Self.isUnconverted(string, selection: selectedRange)
        super.setMarkedText(string, selectedRange: selectedRange, replacementRange: replacementRange)
        onMarkedTextChange?(self.string)
    }

    private static func isUnconverted(_ value: Any, selection: NSRange) -> Bool {
        guard let text = value as? NSAttributedString, text.length > 0,
              selection == NSRange(location: text.length, length: 0) else { return false }
        let full = NSRange(location: 0, length: text.length)
        var range = NSRange()
        let attributes = text.attributes(at: 0, longestEffectiveRange: &range, in: full)
        guard range == full, let underline = attributes[.underlineStyle] as? Int else { return false }
        let clause = attributes[.markedClauseSegment]
        return underline == NSUnderlineStyle.thick.rawValue && clause == nil
            || underline == NSUnderlineStyle.single.rawValue && (clause == nil || clause as? Int == 0)
    }

    override func keyDown(with event: NSEvent) {
        if unconverted, hasMarkedText(), selectedRange() == NSRange(location: NSMaxRange(markedRange()), length: 0),
           event.modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty,
           event.keyCode == 125 || event.keyCode == 126, predictionsAreOff() {
            insertText((string as NSString).substring(with: markedRange()), replacementRange: markedRange())
            inputContext?.discardMarkedText()
            super.doCommand(by: event.keyCode == 125 ? #selector(NSResponder.moveDown(_:)) : #selector(NSResponder.moveUp(_:)))
            return
        }
        wasMarkedBeforeKeyDown = hasMarkedText()
        defer { wasMarkedBeforeKeyDown = false }
        super.keyDown(with: event)
    }

    override func doCommand(by selector: Selector) {
        if Self.isCompositionCommand(selector, in: self) { return }
        super.doCommand(by: selector)
    }

    static func isCompositionCommand(_ selector: Selector, in editor: NSTextView) -> Bool {
        // The input method can clear the mark before forwarding a command from the same key.
        guard editor.hasMarkedText() || (editor as? CommandFieldEditor)?.wasMarkedBeforeKeyDown == true else { return false }
        switch selector {
        case #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.moveUp(_:)),
             #selector(NSResponder.moveDown(_:)), #selector(NSResponder.cancelOperation(_:)):
            return true
        default:
            return false
        }
    }

    override func readSelection(from pasteboard: NSPasteboard, type: NSPasteboard.PasteboardType) -> Bool {
        guard let text = pasteboard.string(forType: .string) else {
            return super.readSelection(from: pasteboard, type: type)
        }
        insertText(commandBarPastedText(text: text), replacementRange: selectedRange())
        return true
    }
}
