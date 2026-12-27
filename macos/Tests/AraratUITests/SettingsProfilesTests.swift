import AppKit
import AraratKit
import Combine
import SwiftUI
import Testing
@testable import AraratUI

private final class ProfileDeleteProbeWindow: NSWindow {
    override var isKeyWindow: Bool { true }
}

@Test @MainActor
func profileDeleteProbeReacquiresTheOffscreenMarkerAfterAPaneScrollReset() async throws {
    _ = NSApplication.shared
    let profiles = ["Default", "Profile 1", "Profile 2"].map { WorkspaceProfile(directory: $0, name: "Work") }
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let store = try WorkspaceStore.open(path: directory.appendingPathComponent("db").path)
    var snapshot = try store.createSpace(windowId: "w", name: "Home", spaceId: "home")
    snapshot.profiles = profiles
    let adapter = WorkspaceAdapter(windowID: "profile-delete-scroll")
    let model = SettingsModel(snapshot: snapshot, adapter: adapter, publish: { _ in }, resetWidth: {},
                              keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
    model.requestProfileDeletion = { _ in }
    let controller = SettingsWindowController(model: model, orderWindowFront: { _ in })
    let window = ProfileDeleteProbeWindow(contentRect: NSRect(x: 0, y: 0, width: 760, height: 540),
                                          styleMask: [.titled], backing: .buffered, defer: false)
    window.contentViewController = controller.window?.contentViewController
    defer { window.contentViewController = nil }
    let probe = SettingsCheckProbe(controller: controller, window: window)
    let id = "profile-delete-Profile 2"
    model.navigate(.profiles)
    try await waitUntil {
        probe.layout()
        return probe.profileDeleteEnabled("Profile 2") == true
    }
    for _ in 0..<2 {
        #expect(probe.scrollDetail(to: 0))
        #expect(probe.profileControlPoint(id) == nil)
        try await waitUntil { probe.profileControlPoint(id) != nil }
    }
    let point = try #require(probe.profileControlPoint(id))
    let root = try #require(window.contentView)
    let clip = try #require(probe.detailScrollView?.contentView)
    #expect(clip.bounds.contains(clip.convert(point, from: nil)))
    let marker = try #require(probe.profileMarker(id))
    let local = root.convert(point, from: nil)
    #expect(marker.frame.midX == local.x)
    #expect(marker.frame.midY == (root.isFlipped ? local.y : root.bounds.height - local.y))
}

@Test @MainActor
func profileDeleteMarkersReportRenderedEnabledState() async throws {
    _ = NSApplication.shared
    let normal = WorkspaceProfile(directory: "Default", name: "Personal")
    let other = WorkspaceProfile(directory: "Profile 1", name: "Personal")
    let snapshot = WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: [], profiles: [normal])
    let adapter = WorkspaceAdapter(windowID: "profile-deletion-markers")
    let model = SettingsModel(snapshot: snapshot, adapter: adapter, publish: { _ in }, resetWidth: {},
                              keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
    model.requestProfileDeletion = { _ in }
    let controller = SettingsWindowController(model: model, orderWindowFront: { _ in })
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 580, height: 420),
                          styleMask: [], backing: .buffered, defer: false)
    let content = NSHostingView(rootView: SettingsProfilesSection(model: model))
    window.contentView = content
    defer { window.contentView = nil }
    let probe = SettingsCheckProbe(controller: controller, window: window)

    probe.layout()
    #expect(probe.profileDeleteEnabled(normal.directory) == false)
    #expect(probe.profileDeleteEnabled(other.directory) == nil)
    #expect(probe.profileMarker("profile-delete-last-Default")?.frame.isEmpty == false)

    model.update(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: [],
                                             profiles: [normal, other]))
    try await waitUntil {
        probe.layout()
        return probe.profileDeleteEnabled(normal.directory) == false && probe.profileDeleteEnabled(other.directory) == false
            && probe.profileMarker("profile-new-space-Default") != nil && probe.profileMarker("profile-new-space-Profile 1") != nil
    }
    #expect(probe.profileMarker("profile-delete-last-Default") == nil)
    #expect(probe.renderedProfileLabel(normal.directory) == "Personal (Default)")
    #expect(probe.renderedProfileLabel(other.directory) == "Personal (Profile 1)")
    #expect(probe.renderedProfileLabel("missing") == nil)
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let store = try WorkspaceStore.open(path: directory.appendingPathComponent("db").path)
    var received = try store.createSpace(windowId: "w", name: "Home", spaceId: "home")
    received.profiles = [normal]
    received.deletedElsewhere = [other]
    model.update(snapshot: received)
    try await waitUntil {
        probe.layout()
        return probe.profileDeleteEnabled(other.directory) == true
            && probe.profileMarker("profile-keep-Profile 1")?.enabled == true
            && probe.profileMarker("profile-new-space-Profile 1") == nil
    }
    #expect(probe.renderedProfileLabel(other.directory) == "Personal (Profile 1)")
    #expect(probe.profileDeleteEnabled(normal.directory) == false)
    model.profileDeletionState = .running(other.directory, .preparing, canCancel: true)
    try await waitUntil {
        probe.layout()
        return probe.profileDeleteEnabled(other.directory) == false
            && probe.profileMarker("profile-keep-Profile 1")?.enabled == false
    }
    received.deletingProfile = WorkspaceProfile(directory: "Profile 2", name: "Lab")
    model.update(snapshot: received)
    model.profileDeletionState = .running("Profile 2", .deleting, canCancel: false)
    #expect(model.profileDeletionLabel("Profile 2") == "Lab")
    #expect(model.profileDeletionState.message == "Deleting the profile…")
    try await waitUntil {
        probe.layout()
        return probe.profileDeleteEnabled(other.directory) == false
            && probe.profileMarker("profile-delete-wait-Profile 1")?.text == "Ararat can delete only one profile at a time."
            && probe.profileMarker("profile-delete-wait-Default") != nil
            && probe.profileMarker("profile-keep-Profile 1")?.enabled == true
    }
    model.profileDeletionState = .failed("Profile 2", "Permission denied", canRetry: true)
    #expect(model.profileDeletionLabel("Profile 2") == "Lab")
    received.deletingProfile = nil
    model.profileDeletionState = .cancelled(other.directory)
    received.spaces = []
    model.update(snapshot: received)
    try await waitUntil {
        probe.layout()
        return probe.profileDeleteEnabled(other.directory) == false
            && probe.profileMarker("profile-delete-wait-Profile 1") == nil
            && probe.profileMarker("profile-keep-Profile 1")?.enabled == true
    }
    model.update(snapshot: snapshot)
    try await waitUntil {
        probe.layout()
        return probe.profileMarker("profile-keep-Profile 1") == nil && probe.profileDeleteEnabled(other.directory) == nil
    }
    #expect(!window.isVisible)
}

@Test @MainActor
func profileDeletionConfirmationUsesTheDisplayedPreviewAndDefaultsToCancel() throws {
    _ = NSApplication.shared
    let normal = WorkspaceProfile(directory: "Default", name: "Work")
    let named = WorkspaceProfile(directory: "Profile 1", name: "Work")
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let store = try WorkspaceStore.open(path: directory.appendingPathComponent("db").path)
    var snapshot = try store.createSpace(windowId: "w", name: "Home", spaceId: "home")
    snapshot.profiles = [normal, named]
    let adapter = WorkspaceAdapter(windowID: "profile-deletion-confirmation")
    let model = SettingsModel(snapshot: snapshot, adapter: adapter, publish: { _ in }, resetWidth: {},
                              keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
    let controller = SettingsWindowController(model: model, orderWindowFront: { _ in })
    let window = try #require(controller.window)
    defer { window.contentViewController = nil }
    let states = CurrentValueSubject<SettingsProfileDeletionState, Never>(.idle)
    let preview = ProfileDeletionPreview(directory: named.directory, fallback: normal.directory, ruleCount: 3, logicalProfileId: nil)
    var requested: [String] = []
    var confirmed: [ProfileDeletionPreview] = []
    var cancels = 0
    var retries = 0
    controller.configureProfileDeletion(preview: { directory in requested.append(directory); return preview },
                                        confirm: { confirmed.append($0) }, cancel: { cancels += 1 },
                                        retry: { retries += 1 }, state: states.eraseToAnyPublisher())
    var alert: NSAlert?
    var answer: ((NSApplication.ModalResponse) -> Void)?
    controller.presentSheet = { sheet, _, completion in alert = sheet; answer = completion }
    #expect(model.profileLabel(named.directory) == "Work (Profile 1)")
    #expect(model.canDeleteProfile(named.directory))
    model.requestProfileDeletion?(named)
    let sheet = try #require(alert)
    #expect(sheet.messageText == "Delete profile ‘Work’ from this Mac?")
    #expect(sheet.informativeText.contains("Profile directory: Profile 1"))
    #expect(sheet.informativeText.contains("3 rules owned by or targeting this profile"))
    #expect(sheet.informativeText.contains("Archived tabs move to a remaining profile’s Archive."))
    #expect(sheet.informativeText.contains("Saved files stay. This cannot be undone."))
    #expect(sheet.window.defaultButtonCell?.title == "Cancel")
    #expect(sheet.buttons.last?.hasDestructiveAction == true)
    #expect(sheet.buttons.last?.title == "Delete Profile")
    func key(_ code: UInt16, characters: String, in window: NSWindow) throws -> NSEvent {
        try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                                     timestamp: ProcessInfo.processInfo.systemUptime,
                                     windowNumber: window.windowNumber, context: nil,
                                     characters: characters, charactersIgnoringModifiers: characters,
                                     isARepeat: false, keyCode: code))
    }
    let returnKey = try key(36, characters: "\r", in: sheet.window)
    #expect(controller.handleConfirmationKey(returnKey, targetWindow: sheet.window) === returnKey)
    let unrelatedEscape = try key(53, characters: "\u{1b}", in: window)
    #expect(controller.handleConfirmationKey(unrelatedEscape, targetWindow: window) === unrelatedEscape)
    #expect(controller.handleConfirmationKey(try key(53, characters: "\u{1b}", in: sheet.window), targetWindow: sheet.window) == nil)
    answer?(.alertSecondButtonReturn)
    #expect(confirmed.isEmpty)

    model.requestProfileDeletion?(named)
    window.close()
    answer?(.alertSecondButtonReturn)
    #expect(confirmed.isEmpty)

    model.requestProfileDeletion?(named)
    answer?(.alertFirstButtonReturn)
    #expect(confirmed.isEmpty)
    model.requestProfileDeletion?(named)
    answer?(.alertSecondButtonReturn)
    #expect(confirmed == [preview])
    #expect(requested == Array(repeating: named.directory, count: 4))

    snapshot.profiles = [normal]
    snapshot.deletedElsewhere = [named]
    model.update(snapshot: snapshot)
    model.requestProfileDeletion?(named)
    #expect(alert?.informativeText.contains("Archived tabs stay in Archive.") == true)
    #expect(alert?.messageText == "Delete data for ‘Work’ from this Mac?")
    #expect(alert?.buttons.last?.title == "Delete Data")
    #expect(alert?.window.defaultButtonCell?.title == "Cancel")
    answer?(.alertFirstButtonReturn)
    #expect(confirmed == [preview])
    #expect(model.canDeleteProfile(named.directory))
    snapshot.profiles = [normal, named]
    snapshot.deletedElsewhere = []
    model.update(snapshot: snapshot)

    states.send(.running(named.directory, .downloads, canCancel: true))
    #expect(!model.canDeleteProfile(named.directory))
    #expect(model.profileDeletionState.message.contains("downloads"))
    model.cancelProfileDeletion?()
    #expect(cancels == 1)
    states.send(.running(named.directory, .beforeUnload, canCancel: true))
    #expect(model.profileDeletionState.message.contains("Choosing to stay"))
    states.send(.cancelled(named.directory))
    #expect(model.profileDeletionState.message.contains("No profile data was deleted"))
    #expect(model.canDeleteProfile(named.directory))
    states.send(.failed(named.directory, "Try again.", canRetry: true))
    #expect(!model.canDeleteProfile(named.directory))
    model.retryProfileDeletion?(named.directory)
    #expect(retries == 1)
    states.send(.blocked(named.directory, "Ararat cannot verify this profile directory."))
    #expect(model.profileDeletionState.directory == named.directory)
    #expect(!model.canDeleteProfile(normal.directory))
    model.requestProfileDeletion?(normal)
    #expect(model.profileDeletionState.message.contains("cannot verify"))
    model.cancelProfileDeletion?()
    #expect(cancels == 2)
    for reason in ["Cancellation was interrupted.", "The cancellation could not be saved."] {
        states.send(.blocked(named.directory, reason))
        #expect(model.profileDeletionState.message == "\(reason) Choose Cancel Deletion to clear this pending deletion.")
    }
    states.send(.cancellationCompleted(named.directory, registered: false))
    #expect(model.profileDeletionState.message.contains("This profile is still unavailable."))
    #expect(model.canDeleteProfile(named.directory))
    states.send(.cancellationCompleted(named.directory, registered: true))
    #expect(model.profileDeletionState.message.contains("The profile and its remaining data were kept."))
    #expect(model.canDeleteProfile(named.directory))
    states.send(.deleted(named.directory, named.name))
    model.update(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: [], profiles: [normal]))
    #expect(model.profileDeletionLabel(named.directory) == "Work")
    #expect(!model.canDeleteProfile(normal.directory))
}

@Test @MainActor
func profileDeletionDeadEndCreatesASpaceInARegisteredOtherProfile() async throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let store = try WorkspaceStore.open(path: directory.appendingPathComponent("workspace.sqlite").path)
    let session = WorkspaceSession()
    let windowID = "profile-deletion-space"
    let adapter = WorkspaceAdapter(windowID: windowID, session: session)
    session.queue.sync { session.store = store }
    let original = try store.createSpace(windowId: windowID, name: "Original", spaceId: "original")
    try store.registerRegularProfiles(directories: ["Profile 1", "Empty"])
    let model = SettingsModel(snapshot: store.snapshot(windowId: windowID), adapter: adapter, publish: { _ in },
                              resetWidth: {}, keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
    model.requestProfileDeletion = { _ in }
    #expect(model.spacesInProfile("Default").contains { $0.title == "Original" })
    #expect(!model.canDeleteProfile("Default"))
    #expect(model.profilesForNewSpace("Default").map(\.directory) == ["Empty", "Profile 1"])
    try await withCheckedThrowingContinuation { continuation in
        model.createSpace("Other", inProfile: "Profile 1") { continuation.resume(with: $0) }
    }
    #expect(model.spacesInProfile("Profile 1").map(\.title) == ["Other"])
    #expect(model.snapshot.shownSpaceId == original.shownSpaceId)
    #expect(model.profilesForNewSpace("Default").isEmpty)
    #expect(model.profilesForNewSpace("Empty").map(\.directory) == ["Empty"])
    #expect(throws: CoreError.self) {
        try store.createSpaceInProfile(windowId: windowID, name: "Missing", spaceId: "missing", directory: "Profile 2")
    }
    for space in model.spacesInProfile("Default") {
        _ = try store.liveDeleteSpace(windowId: windowID, spaceId: space.id)
    }
    let preview = try store.previewProfileDeletion(directory: "Default", registered: [])
    try store.beginProfileDeletion(preview: preview)
    #expect(throws: CoreError.self) {
        try store.createSpaceInProfile(windowId: windowID, name: "Blocked", spaceId: "blocked", directory: "Default")
    }
}

@Test @MainActor
func settingsNamePasteNeverLaysOutTheDiscardedText() throws {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 180, height: 28),
                          styleMask: [], backing: .buffered, defer: false)
    let field = NameField(frame: window.contentLayoutRect)
    field.cell?.isScrollable = true
    window.contentView = field
    defer { window.contentView = nil }
    window.makeFirstResponder(field)
    let editor = try #require(field.currentEditor() as? NSTextView)
    let storage = try #require(editor.textStorage)
    let observer = NotificationCenter.default.addObserver(forName: NSTextStorage.didProcessEditingNotification,
                                                          object: storage, queue: nil) { _ in
        MainActor.assumeIsolated {
            #expect(editor.string.utf8.count <= 4096)
        }
    }
    defer { NotificationCenter.default.removeObserver(observer) }
    let pasteboard = NSPasteboard.withUniqueName()
    defer { pasteboard.releaseGlobally() }
    pasteboard.setString(String(repeating: "a", count: 1_049_000), forType: .string)
    _ = editor.readSelection(from: pasteboard, type: .string)
    #expect(editor.string == String(repeating: "a", count: 4096))
}
