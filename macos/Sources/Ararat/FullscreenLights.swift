import AppKit

struct FullscreenLights {
  struct Button {
    let hidden: Bool
    let alpha: CGFloat
    let attached: Bool
    let sameWindow: Bool
  }

  static func matches(_ buttons: [Button?], fullscreen: Bool) -> Bool {
    buttons.count == 3 && buttons.allSatisfy {
      guard let button = $0 else { return false }
      return button.hidden == !fullscreen && button.alpha == 1 && button.attached
        && (fullscreen || button.sameWindow)
    }
  }

  @MainActor
  static func check(_ window: NSWindow, fullscreen: Bool, details: inout [String: Any]) -> Bool {
    let types: [(String, NSWindow.ButtonType)] = [
      ("close", .closeButton), ("minimize", .miniaturizeButton), ("zoom", .zoomButton)
    ]
    let buttons = types.map { name, type -> Button? in
      guard let button = window.standardWindowButton(type) else {
        details[name] = NSNull()
        return nil
      }
      let value = Button(hidden: button.isHidden, alpha: button.alphaValue,
                         attached: button.window != nil, sameWindow: button.window === window)
      details[name] = ["isHidden": value.hidden, "alphaValue": value.alpha,
                       "attached": value.attached, "sameWindow": value.sameWindow] as [String: Any]
      return value
    }
    return matches(buttons, fullscreen: fullscreen)
  }
}
