import AraratKit
import Foundation

@MainActor
final class RelaunchEmptySelectionCheck {
  private static let shown = "relaunch-empty-shown"
  private static let departed = "relaunch-empty-departed"
  private static let unvisited = "relaunch-empty-unvisited"
  private var checkedSpaces = 0
  private var checkingSwitch = false
  private(set) var conditions: [String: Bool] = [:]

  static func seed(_ runtime: Runtime) throws -> String {
    guard let session = runtime.adapter?.session, let initial = runtime.snapshot.shownSpaceId else {
      throw CocoaError(.featureUnsupported)
    }
    let child = Runtime(windowID: UUID().uuidString)
    child.root = runtime
    try child.start(session: session, shownSpace: initial)
    runtime.children.append(child)

    let snapshot = try session.queue.sync {
      guard let store = session.store else { throw CocoaError(.featureUnsupported) }
      func reserve(window: String, space: String) throws -> LiveCommand {
        _ = try store.createSpace(windowId: window, name: space, spaceId: space)
        let url = "about:blank?\(space)"
        guard let item = try store.createTab(windowId: window, url: url).selectedId else {
          throw CocoaError(.fileReadCorruptFile)
        }
        return try store.liveOpen(windowId: window, item: item, url: url)
      }
      let temporary = UUID().uuidString
      let unseenOpen = try reserve(window: temporary, space: unvisited)
      let departedOpen = try reserve(window: child.windowID, space: departed)
      let shownOpen = try reserve(window: child.windowID, space: shown)
      guard store.liveCancel(commandId: unseenOpen.id, displayedItem: nil),
            store.liveCancel(commandId: departedOpen.id, displayedItem: nil),
            store.liveCancel(commandId: shownOpen.id, displayedItem: nil) else { throw CocoaError(.featureUnsupported) }
      try store.closeWindow(windowId: temporary, quitting: false)
      try store.flush()
      return store.snapshot(windowId: child.windowID)
    }
    child.show(snapshot)
    child.host?.window().orderFront(nil)
    guard isEmpty(child, space: shown), child.host?.window().isVisible == true else {
      throw CocoaError(.featureUnsupported)
    }
    return child.windowID
  }

  func verify(_ runtime: Runtime, windowID: String) -> Bool? {
    guard let child = runtime.children.first(where: { $0.windowID == windowID }) else { return false }
    guard runtime.adapter?.session.restoringWindows.isEmpty == true, !checkingSwitch else { return nil }
    if checkedSpaces == 0 {
      child.host?.window().orderFront(nil)
      conditions["empty_shown_space_restored"] = Self.isEmpty(child, space: Self.shown)
      checkedSpaces += 1
    }
    let switches = [(Self.departed, "empty_departure_restored"), (Self.unvisited, "first_visit_stayed_empty")]
    if checkedSpaces <= switches.count {
      let (space, condition) = switches[checkedSpaces - 1]
      checkingSwitch = true
      child.switchWorkspaceSpace(space, selectRow: true) { [weak self, weak child] generation in
        guard let self else { return }
        self.conditions[condition] = generation != nil && child.map { Self.isEmpty($0, space: space) } == true
        self.checkedSpaces += 1
        self.checkingSwitch = false
      }
      return nil
    }
    return conditions.values.allSatisfy { $0 }
  }

  private static func isEmpty(_ runtime: Runtime, space: String) -> Bool {
    guard runtime.snapshot.shownSpaceId == space, runtime.snapshot.selectedId == nil,
          let rows = runtime.snapshot.spaces.first(where: { $0.id == space })?.today,
          rows.count == 1, rows.allSatisfy(\.unloaded),
          runtime.host?.tabs().isEmpty == true, runtime.host?.activeItemId() == nil,
          runtime.container?.checkEmptyCardVisible == true, let session = runtime.adapter?.session else { return false }
    return session.queue.sync {
      guard let store = session.store else { return false }
      return rows.allSatisfy { store.liveTab(item: $0.id) == nil }
    }
  }
}
