import AppKit
@testable import AraratKit
import SwiftUI
import Testing
@testable import AraratUI

@Test func syncPairingChangesClearEarlierAnswersAndKeepOtherPairs() {
    var choices = SyncSettingsChoices()
    choices.profiles = ["one":"A", "two":"B"]
    choices.resolve(key: .init(kind: "space", schema: 1, id: "old"), field: "profile", choice: "Local")
    choices.pair(shared: "A", local: nil)
    #expect(choices.profiles == ["two":"B"])
    #expect(choices.directories["A"] != nil)
    #expect(choices.values.isEmpty)
    choices.pair(shared: "A", local: "two")
    #expect(choices.profiles == ["two":"A"])
    #expect(choices.directories.isEmpty)
}

@Test func syncPastedCodeOnlyTrimsSurroundingWhitespace() {
    #expect(SyncSettingsPane.pastedCode(" 01234567\n") == "01234567")
    #expect(SyncSettingsPane.pastedCode(" 0123 4567 ") == "0123 4567")
}

@Test func syncProfileAllocationRequiresAnUnusedEmptyDirectory() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let name = SyncProfileDirectory.newName()
    let directory = root.appendingPathComponent(name)
    try SyncProfileDirectory.create(name, in: root, registered: [])
    try SyncProfileDirectory.verify(name, in: root, registered: [])
    #expect(throws: (any Error).self) { try SyncProfileDirectory.create(name, in: root, registered: []) }
    #expect(throws: (any Error).self) { try SyncProfileDirectory.verify(name, in: root, registered: [name.lowercased()]) }
    #expect(throws: (any Error).self) { try SyncProfileDirectory.create("../other", in: root, registered: []) }
    try Data().write(to: directory.appendingPathComponent("Preferences"))
    #expect(throws: (any Error).self) { try SyncProfileDirectory.verify(name, in: root, registered: []) }
    let alias = SyncProfileDirectory.newName()
    try FileManager.default.createSymbolicLink(at: root.appendingPathComponent(alias), withDestinationURL: directory)
    #expect(throws: (any Error).self) { try SyncProfileDirectory.verify(alias, in: root, registered: []) }
}

@Test func addedProfilesSkipTakenNamesAndAbandonedDirectories() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let taken = SyncProfileDirectory.newName()
    let registered = SyncProfileDirectory.newName()
    try SyncProfileDirectory.create(taken, in: root, registered: [])
    let fresh = SyncProfileDirectory.newName()
    var names = [registered, taken, fresh]
    let result = try SyncProfileDirectory.allocate(1, in: root, registered: [registered.lowercased()]) { names.removeFirst() }
    #expect(result == [fresh])
    try Data().write(to: root.appendingPathComponent(taken).appendingPathComponent("Preferences"))
    #expect(try SyncProfileDirectory.allocate(0, in: root, registered: [taken], existing: [taken]).isEmpty)
    #expect(throws: (any Error).self) {
        try SyncProfileDirectory.allocate(0, in: root, registered: [registered], existing: [registered])
    }
    try SyncProfileDirectory.verify(fresh, in: root, registered: [])
    try SyncProfileDirectory.create(registered, in: root, registered: [])
    #expect(try SyncProfileDirectory.allocate(0, in: root, registered: [registered], existing: [registered]).isEmpty)
    #expect(throws: (any Error).self) {
        try SyncProfileDirectory.allocate(1, in: root, registered: []) { taken }
    }
    #expect(throws: (any Error).self) {
        try SyncProfileDirectory.allocate(1, in: root.appendingPathComponent("missing"), registered: [])
    }
}

@Test func thirdProfileFailureRemovesOnlyNewEmptyDirectories() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let taken = SyncProfileDirectory.newName()
    try SyncProfileDirectory.create(taken, in: root, registered: [])
    var available = [SyncProfileDirectory.newName(), SyncProfileDirectory.newName()]
    #expect(throws: CoreError.self) {
        try SyncProfileDirectory.allocate(3, in: root, registered: []) {
            available.popLast() ?? taken
        }
    }
    #expect(try FileManager.default.contentsOfDirectory(atPath: root.path) == [taken])
}

@Test(arguments: [true, false]) func interruptedProfileBatchRetriesWithFreshNames(removed: Bool) throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let first = SyncProfileDirectory.newName()
    let directory = root.appendingPathComponent(first)
    var calls = 0
    #expect(throws: (any Error).self) {
        try SyncProfileDirectory.allocate(2, in: root, registered: []) {
            calls += 1
            if calls == 1 { return first }
            if removed { try? FileManager.default.removeItem(at: directory) }
            else { try? Data().write(to: directory.appendingPathComponent(".DS_Store")) }
            return SyncProfileDirectory.newName()
        }
    }
    #expect(FileManager.default.fileExists(atPath: directory.appendingPathComponent(".DS_Store").path) == !removed)
    let retry = try SyncProfileDirectory.allocate(2, in: root, registered: [])
    #expect(Set(retry).count == 2)
    #expect(!retry.contains(first))
    for name in retry { try SyncProfileDirectory.verify(name, in: root, registered: []) }
    try Data().write(to: root.appendingPathComponent(retry[0]).appendingPathComponent(".DS_Store"))
    #expect(try SyncProfileDirectory.allocate(0, in: root, registered: retry, existing: retry).isEmpty)
}

@Test func syncReviewGroupsPagesAndKeepsNamesSeparate() {
    let questions = ["kind.url", "title", "kind.url"].enumerated().map { index, field in
        SyncReview.Question(key: .init(kind: "item", schema: 1, id: String(index)),
                            field: field, title: "Tab", result: "Tab name", detail: "", local: "A", shared: "B")
    }
    let catalog = SyncReview.Catalog(profiles: [])
    let review = SyncReview(mapping_options: .init(local: catalog, shared: catalog), profiles: [:],
                            missing: [], summary: [], questions: questions, oversized: [], blockers: [])
    var choices = SyncSettingsChoices()
    choices.answer(review.pages, "KeepBoth")
    #expect(choices.values.map(\.key.id) == ["0", "2"])
    #expect(choices.values.allSatisfy { $0.choice == "KeepBoth" })
    #expect(review.remaining == "Answer 2 questions to continue")
    #expect(choices.answers.map(\.text) == ["Pages: both, 2 tabs"])
    choices.answer([questions[1]], "Remote")
    #expect(choices.answers.last?.text == "Tab name: B (other Macs)")
    choices.reopen(choices.answers[0])
    #expect(choices.values.map(\.field) == ["title"])
    #expect(choices.answers.map(\.text) == ["Tab name: B (other Macs)"])
    choices.answer(review.pages, "Local")
    #expect(choices.answers.last?.text == "Pages: this Mac, 2 tabs")
    choices.reopen(choices.answers[0])
    #expect(choices.values.map(\.key.id) == ["0", "2"])
    choices.answer([questions[1]], "Local")
    #expect(choices.answers.last?.text == "Tab name: A (this Mac)")
    choices.pair(shared: "A", local: "one")

    #expect(choices.answers.isEmpty)
    #expect(!review.ready)

}

@Test func syncReviewBlocksOversizedContainersOnBothScreens() {
    let catalog = SyncReview.Catalog(profiles: [])
    for (kind, allowed) in [("space", false), ("profile_name", false), ("item", false),
                            ("item", true), ("routing_rule", true), ("settings", true)] {
        let record = OversizedRecord(key: .init(kind: kind, schema: 1, id: "test"),
                                     name: "Work", allowed: allowed, advice: "Shorten the name.")
        var choices = SyncSettingsChoices()
        choices.exclude(record)
        #expect(choices.keepLocal.contains(record.key) == allowed)
        let review = SyncReview(mapping_options: .init(local: catalog, shared: catalog), profiles: [:],
                                missing: [], summary: [], questions: [], oversized: [record], blockers: [])
        #expect(!review.ready)
    }
}

@Test @MainActor func syncReviewIncludesAndKeepsSavedLocalRecordsIndividually() throws {
    let app = NSApplication.shared
    let enhanced = app.value(forKey: "accessibilityEnhancedUserInterface")
    app.setValue(true, forKey: "accessibilityEnhancedUserInterface")
    defer { app.setValue(enhanced, forKey: "accessibilityEnhancedUserInterface") }
    let settings = SyncRecordKey(kind: "settings", schema: 1, id: "workspace")
    let tab = SyncRecordKey(kind: "item", schema: 1, id: "one")
    var choices = SyncSettingsChoices()
    choices.keepLocal = [tab, settings]
    choices.inputs = ["keep_local": "saved"]
    let json = """
    {"mapping_options":{"local":{"profiles":[]},"shared":{"profiles":[]}},"profiles":{},
     "missing":[],"summary":[],"questions":[],"oversized":[],"blockers":[],"choices":\(try choices.json()),
     "local_rows":[{"key":{"kind":"item","schema":1,"id":"one"},"name":"One","kind":"Tab","url":"https://one.test/","kept":true}],
     "saved_local":[{"key":{"kind":"settings","schema":1,"id":"workspace"},"name":"Settings"},
                    {"key":{"kind":"item","schema":1,"id":"one"},"name":"tab One"}]}
    """
    let preview = SyncInitialPreview(approval: Data(), readiness: true, previewJson: json)
    choices = try .restored(preview, answers: nil)
    let window = OffscreenKeyWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 600),
                                    styleMask: .borderless, backing: .buffered, defer: false)
    defer { window.contentView = nil }
    func button(_ element: NSObject, named name: String) -> NSObject? {
        if element.value(forKey: "accessibilityRole") as? String == NSAccessibility.Role.button.rawValue,
           ["accessibilityLabel", "accessibilityTitle"].contains(where: { element.value(forKey: $0) as? String == name }) { return element }
        let children = element.value(forKey: "accessibilityChildren") as? [NSObject] ?? []
        return children.lazy.compactMap { button($0, named: name) }.first
    }
    for title in ["Include Settings Again", "Keep Settings on This Mac", "Include All Again"] {
        let host = NSHostingView(rootView: SyncReviewCard(preview: preview, notice: nil, choices: choices,
                                                          update: { choices = $0 }, later: {}, approve: {}))
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        let deadline = ContinuousClock.now + .seconds(5)
        while button(host, named: title) == nil, ContinuousClock.now < deadline {
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
        }
        let control = try #require(button(host, named: title))
        #expect((control as AnyObject).accessibilityPerformPress?() == true)
        #expect(choices.keepLocal.contains(settings) == (title != "Include Settings Again"))
        #expect(choices.keepLocal.contains(tab) == (title != "Include All Again"))
        #expect(choices.inputs["keep_local"] == "saved")
    }
}

@Test func syncReviewCountsOnlyVisibleQuestions() throws {
    let catalog = SyncReview.Catalog(profiles: [])
    let question = SyncReview.Question(key: .init(kind: "space", schema: 1, id: "work"),
                                       field: "title", title: "Name", result: "Space name", detail: "", local: "Work", shared: "Studio")
    func review(_ missing: [String], _ blockers: [String] = []) -> SyncReview {
        SyncReview(mapping_options: .init(local: catalog, shared: catalog), profiles: [:],
                   missing: missing, summary: [], questions: [question], oversized: [], blockers: blockers)
    }
    #expect(review(["one", "two"]).remaining == "Answer 2 questions to continue")
    #expect(review([]).remaining == "Answer 1 question to continue")
    #expect(review([], ["Deleted"]).remaining == nil)
    var choices = SyncSettingsChoices()
    choices.answer([question], "Local")
    #expect(choices.answers.map(\.text) == ["Space name: Work (this Mac)"])
    let json = try choices.json()
    #expect(!json.contains("answers") && !json.contains("spaces"))
}

@Test func syncReviewChangesOnlyTheSelectedAnswer() {
    let names = ["one", "two"].map {
        SyncReview.Question(key: .init(kind: "space", schema: 1, id: $0), field: "title",
                            title: "What should this space be called?", result: "Space name",
                            detail: "", local: "Studio", shared: "Work")
    }
    var choices = SyncSettingsChoices()
    choices.pair(shared: "shared", local: "local")
    choices.answer([names[0]], "Remote")
    choices.answer([names[1]], "Local")
    #expect(choices.answers.first?.text == "Space name: Work (other Macs)")
    choices.reopen(choices.answers[1])
    #expect(choices.profiles == ["local": "shared"])
    #expect(choices.values.map(\.key.id) == ["one"])
    #expect(choices.answers.map(\.key.id) == ["one"])
}

@Test func syncReviewRestoresChoicesAndAnswerTextAfterReopening() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let backup = root.appendingPathComponent("backup.sqlite").path
    var choices = SyncSettingsChoices()
    choices.pair(shared: "shared", local: "local")
    choices.answer([.init(key: .init(kind: "space", schema: 1, id: "work"), field: "title",
                          title: "Name", result: "Space name", detail: "", local: "Studio", shared: "Work")], "Local")
    try SyncReviewDraft(choices: choices.json(), answers: JSONEncoder().encode(choices.answers)).save(backup: backup)
    let draft = try #require(SyncReviewDraft.read(backup: backup))
    let preview = SyncInitialPreview(approval: Data(), readiness: true, previewJson: "{\"choices\":\(draft.choices)}")
    let restored = try SyncSettingsChoices.restored(preview, answers: draft.answers)
    #expect(restored.profiles == ["local": "shared"])
    #expect(restored.answers.map(\.text) == ["Space name: Studio (this Mac)"])
    #expect(restored.values.map(\.choice) == ["Local"])
}

@Test func syncReviewResumesPartialCreationWithoutTakingOccupiedFolders() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let names = [SyncProfileDirectory.newName(), SyncProfileDirectory.newName()]
    for name in names { try SyncProfileDirectory.reserve(name, in: root) }
    try SyncProfileDirectory.create(names[0], in: root, registered: [])
    #expect(throws: (any Error).self) { try SyncProfileDirectory.reserve(names[0], in: root) }
    for name in names {
        try SyncProfileDirectory.resume(name, in: root, registered: [])
        try SyncProfileDirectory.verify(name, in: root, registered: [])
    }
    let file = root.appendingPathComponent(names[1]).appendingPathComponent("Preferences")
    try Data([1]).write(to: file)
    #expect(throws: (any Error).self) { try SyncProfileDirectory.resume(names[1], in: root, registered: []) }
    #expect(try Data(contentsOf: file) == Data([1]))
}

@Test func syncReviewExplainsHowToRecoverFromCoreErrors() {
    for error in ["Invalid schema-1 item membership", "Invalid record reference or membership clock at author's cut",
                  "Expected fixed-width lowercase hex"] {
        let text = SyncSettingsPane.statusMessage(error)
        #expect(!text.contains(error))
        #expect(text.contains("try again"))
    }
    #expect(SyncSettingsPane.statusMessage("Owner approval is for a different preview").contains("Review Workspace Merge"))
}

@Test func syncReviewReopensAllPagesAndDropsNamesForSeparateTabs() {
    func question(_ id: String, _ field: String) -> SyncReview.Question {
        .init(key: .init(kind: "item", schema: 1, id: id), field: field,
              title: "Name", result: "Tab name", detail: "", local: "A", shared: "B")
    }
    var choices = SyncSettingsChoices()
    choices.answer([question("a", "title")], "Local")
    choices.answer([question("a", "kind.url")], "KeepBoth")
    choices.answer([question("b", "kind.url")], "Remote")
    #expect(choices.answers.count == 2)
    choices.reopen(choices.answers.last!)
    #expect(choices.answers.isEmpty)
    #expect(choices.values.isEmpty)
}

@Test func syncReviewDamagedDraftIsIgnoredAndSavedPrivately() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let backup = root.appendingPathComponent("backup").path
    let file = URL(fileURLWithPath: backup + ".review")
    try SyncReviewDraft(choices: "{}", answers: Data("[]".utf8)).save(backup: backup)
    let attributes = try FileManager.default.attributesOfItem(atPath: file.path)
    #expect(attributes[.posixPermissions] as? Int == 0o600)
    try SyncReviewDraft(choices: "{", answers: Data("[]".utf8)).save(backup: backup)
    #expect(SyncReviewDraft.read(backup: backup) == nil)
    try SyncReviewDraft(choices: "{}", answers: Data("broken".utf8)).save(backup: backup)
    #expect(SyncReviewDraft.read(backup: backup) == nil)
    try SyncReviewDraft.discard(backup: backup)
    try SyncReviewDraft.discard(backup: backup)
    #expect(!FileManager.default.fileExists(atPath: file.path))
    try Data("broken".utf8).write(to: file)
    #expect(SyncReviewDraft.read(backup: backup) == nil)
}

@Test func syncReviewReportsTheActualSyncFailure() {
    #expect(SyncSettingsPane.statusMessage("Invalid invitation or eight-digit code") ==
        "Enter the eight-digit code shown on the other Mac.")
    for error in [
        "Pairing authentication failed",
        "Pairing failed. Check the code, and make sure both Macs have the latest version of Ararat. Then create a new invitation."
    ] {
        #expect(SyncSettingsPane.statusMessage(error) ==
            "Check the code. Update Ararat on both Macs, create a new invitation and enter its eight-digit code.")
    }
    for (error, advice) in [
        ("Relay request failed", "connection"),
        ("Relay request failed", "sync server"), ("The relay already hosts a different genesis.", "sync server"),
        ("The relay returned an older epoch.", "sync server"),
        ("Invalid English recovery phrase", "in order"), ("Recovery requires 24 words", "in order"),
        ("Owner approval is for a different preview", "Review Workspace Merge"),
        ("The local or remote inputs need a new preview approval", "Review Workspace Merge"),
        ("Invalid schema-1 item membership", "tabs or link rules"),
        ("Invalid record reference or membership clock at author's cut", "tabs or link rules"),
        ("Expected fixed-width lowercase hex", "sync record"),
        ("Local sync clock is ahead of relay time", "date and time"),
        ("Snapshot clock is ahead of relay time", "date and time"),
        ("Relay returned HTTP 409", "409"), ("Relay returned HTTP 500", "500"),
        ("Relay is reclaiming snapshot storage", "reclaiming"), ("Invalid relay origin", "origin"),
        ("Relay returned HTTP 507", "quota"), ("Relay returned HTTP 429", "retry"),
        ("Relay returned HTTP 401", "could not verify"), ("Relay returned HTTP 403", "refused"),
        ("Signed roster no longer admits this device", "removed"),
        ("The pairing invitation expired.", "expired"), ("The local backup is unavailable.", "backup")
    ] {
        let text = SyncSettingsPane.statusMessage(error)
        print("\(error) → \(text)")
        #expect(!text.localizedCaseInsensitiveContains("relay"))
        #expect(text.contains(advice))
    }
}

@Test func syncReviewRestoresOnlyCurrentAnswersAndPageCounts() throws {
    var choices = SyncSettingsChoices()
    func question(_ id: String, _ field: String) -> SyncReview.Question {
        .init(key: .init(kind: "item", schema: 1, id: id), field: field,
              title: "Name", result: "Tab name", detail: "", local: "A", shared: "B")
    }
    choices.answer([question("a", "title")], "Remote")
    choices.answer([question("a", "kind.url"), question("b", "kind.url")], "Local")
    choices.values.removeAll { $0.key.id == "a" }
    let preview = SyncInitialPreview(approval: Data(), readiness: false, previewJson: "{\"choices\":\(try choices.json())}")
    let current = try SyncSettingsChoices.restored(preview, answers: JSONEncoder().encode(choices.answers))
    #expect(current.answers.map(\.text) == ["Pages: this Mac, 1 tab"])
    #expect(current.answers.first?.key.id == "b")
}

@Test func unclassifiedProfileFailureOffersManualRetry() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.progress = "Up to date"
    status.error = "Could not create an empty profile."
    #expect(status.canRetry)
    #expect(!status.canRetryAutomatically)
    #expect(status.connectionStatus != "Up to date")
    status.error = nil
    #expect(!status.canRetry)
    #expect(status.connectionStatus != "Up to date")
    status.lastVerified = Date()
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 0, sealed: 0, oversized: 0, blocked: 0, dependent: 0, examples: [], first: nil, paused: false)
    #expect(status.connectionStatus == "Up to date")
}

@Test @MainActor func refreshingAddedSpaceKeepsSelectionAndKeyboardFocus() async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let session = WorkspaceSession()
    let window = OffscreenKeyWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300),
                                    styleMask: .borderless, backing: .buffered, defer: false)
    let field = NSTextView()
    window.contentView = field
    let engine = try EngineAdapter(path: root.appendingPathComponent("workspace.sqlite").path,
                                   windowID: "current", card: NSView(), seedSingleCheck: true, session: session)
    defer { engine.shutdown() }
    let store = try #require(session.store)
    let before = try store.createTab(windowId: "current", url: "https://selected.test")
    #expect(before.selectedId != nil)
    #expect(window.makeFirstResponder(field))
    let name = SyncProfileDirectory.newName()
    try store.registerRegularProfiles(directories: [name])
    _ = try store.createSpaceInProfile(windowId: "other", name: "New", spaceId: "new", directory: name)
    var received: WorkspaceSnapshot?
    engine.onSnapshot = { received = $0 }
    engine.refreshAfterSync()
    try await waitUntil { received != nil }
    let after = try #require(received)
    #expect(after.spaces.contains { $0.id == "new" })
    #expect(after.shownSpaceId == before.shownSpaceId)
    #expect(after.selectedId == before.selectedId)
    #expect(window.firstResponder === field)
}

@Test func unsentEditsOverrideTheLastVerification() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.progress = "Up to date"
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 1, sealed: 0, oversized: 0, blocked: 0, dependent: 0, examples: [], first: 7, paused: false)
    #expect(status.connectionStatus == "Waiting to send")
    for reason in ["Relay request failed", "Relay returned HTTP 429"] {
        status.error = reason
        #expect(status.connectionStatus == "Waiting to send")
        status.pending?.queued = 0
        status.pending?.first = nil
        #expect(status.connectionStatus == "Sync interrupted")
        status.pending?.queued = 1
        status.pending?.first = 7
    }
    status.error = "Relay returned HTTP 403"
    #expect(status.authorizationRefused)
    #expect(status.connectionStatus == "Sending stopped")
    status.error = nil
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 0, sealed: 0, oversized: 1, blocked: 0, dependent: 0, examples: [], first: nil, paused: false)
    #expect(status.connectionStatus == "Review unsent edits")
}

@Test func onlyRepeatedConnectedAttemptsAtTheSameEditStopSending() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 1, sealed: 0, oversized: 0, blocked: 0, dependent: 0,
                                 examples: [], first: 7, paused: false)
    let start = ContinuousClock.now
    for seconds in [0, 15, 29] {
        status.recordAttempt(first: 7, now: start.advanced(by: .seconds(seconds)))
        #expect(status.connectionStatus == "Waiting to send")
    }
    status.recordAttempt(first: 7, now: start.advanced(by: .seconds(30)))
    #expect(status.connectionStatus == "Sending stopped")
    #expect(!status.canRetry)
    status.pending?.first = 8
    status.recordAttempt(first: 7, now: start.advanced(by: .seconds(45)))
    #expect(status.connectionStatus == "Waiting to send")
    for seconds in [46, 90] {
        status.recordAttempt(first: 8, now: start.advanced(by: .seconds(seconds)))
        #expect(status.connectionStatus == "Waiting to send")
    }
    status.recordAttempt(first: nil)
    status.recordAttempt(first: 8, now: start.advanced(by: .seconds(100)))
    #expect(status.connectionStatus == "Waiting to send")
}

@Test func heldEditsAndStorageReceiptsRemainVisible() {
    #expect(SyncSettingsPane.statusMessage("Unsupported sync envelope version") == "Sync is paused. Update Ararat to continue.")
    var status = WorkspaceSyncStatus()
    status.active = true
    status.progress = "Up to date"
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 0, sealed: 0, oversized: 0, blocked: 2, dependent: 0,
                                 examples: ["Travel", "Rail"], first: nil, paused: false)
    #expect(status.connectionStatus == "Update Ararat")
    status.pending?.blocked = 0
    status.pending?.paused = false
    status.pending?.dependent = 1
    #expect(status.connectionStatus == "Review unsent edits")
    status.pending?.dependent = 0
    status.pending?.sealed = 1
    #expect(status.connectionStatus == "Waiting for confirmation")
    status.progress = "Sent"
    #expect(status.connectionStatus == "Sent")
    status.error = "Relay returned HTTP 507"
    #expect(!status.authorizationRefused)
    #expect(status.connectionStatus == "Sending stopped")
    status.error = "Relay returned HTTP 503"
    #expect(status.connectionStatus == "Waiting to send")
}

@Test func pausedSyncTakesPrecedenceOverQueuedAndHeldEdits() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.error = "Unsupported sync envelope version"
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 1, sealed: 0, oversized: 0, blocked: 0, dependent: 0,
                                 examples: [], first: 7, paused: true)
    #expect(status.connectionStatus == "Sending stopped")
    status.pending?.blocked = 1
    #expect(status.connectionStatus == "Sending stopped")
    status.pending?.queued = 0
    #expect(status.connectionStatus == "Sending stopped")
}

@Test func syncHeldEditsWithPendingWorkAndConnectionFailures() {
    var status = WorkspaceSyncStatus()
    status.active = true
    let item = SyncHeldItem(kind: "item", id: "a", label: "Work › Research", address: "https://example.test",
                            sharedName: "Research", sharedPlace: "Archive", deleted: false)
    let group = SyncHeldEdit(id: "g", items: [item], detached: false, reason: "")
    status.pending = SyncPending(visitsOnly: false, visitsFirst: false, queued: 1, sealed: 0, oversized: 0, blocked: 0,
                                 dependent: 0, examples: [], first: 7, paused: false, reviews: [group])
    #expect(status.connectionStatus == "Review unsent edits")
    #expect(!status.canRetry)
    status.pending?.blocked = 1
    #expect(status.connectionStatus == "Review unsent edits")
    status.pending?.queued = 0
    #expect(status.connectionStatus == "Review unsent edits")
    status.pending?.reviews = []
    #expect(status.connectionStatus == "Update Ararat")
    status.pending?.blocked = 0
    status.pending?.reviews = [group]
    #expect(status.connectionStatus == "Review unsent edits")
    status.recordFailure(CoreError.Store(message: "Relay request failed"))
    #expect(status.canRetry)
    for kind in [SyncFailureKind.temporaryNetwork, .temporaryDatabase] {
        status.recordFailure(CoreError.Sync(message: "changed wording", kind: kind))
        #expect(status.canRetry)
        status.retryAt = Date.distantFuture
        #expect(!status.canRetry)
        status.retryAt = nil
    }
    for error in ["Relay returned HTTP 403", "Relay returned HTTP 409",
                  "Relay returned HTTP 429", "Relay returned HTTP 507", "Invalid signature"] {
        status.error = error
        #expect(status.canRetry)
        #expect(status.connectionStatus != "Review unsent edits")
    }
    status.recordFailure(CoreError.Sync(message: "Relay request failed", kind: .other))
    #expect(status.canRetry)
    #expect(!status.canRetryAutomatically)
    status.recordFailure(CoreError.Store(message: "key removal failed"), resetting: true)
    #expect(status.canRetry)
    status.recordFailure(CoreError.Sync(message: "reset", kind: .interruptedReset))
    #expect(status.canRetry)
    status.error = nil
    #expect(!status.canRetry)
    status.pending?.paused = true
    status.recordFailure(CoreError.Sync(message: "offline", kind: .temporaryNetwork))
    #expect(!status.canRetry)
    #expect(status.connectionStatus == "Sending stopped")
}

@Test func unauthorizedMacCanRetryWithoutAssumingRemoval() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.recordFailure(CoreError.Sync(message: "Relay returned HTTP 401", kind: .other))
    #expect(status.canRetry)
    #expect(!status.canRetryAutomatically)
    #expect(SyncSettingsPane.statusMessage(status.error!) == "The sync server could not verify this Mac. Your edits stay on this Mac. Try again in five minutes. If this continues, check Devices on another Mac.")
    status.recordFailure(CoreError.Sync(message: "Relay returned HTTP 403", kind: .other))
    #expect(SyncSettingsPane.statusMessage(status.error!).contains("may have been removed"))
}

private func keptProfile(_ label: String, spaces: Int = 0, tabs: Int = 0, folders: Int = 0, splits: Int = 0,
                         rules: Int = 0, archived: Int = 0, recreated: Int = 0) -> SyncReview.KeptProfile {
    .init(label: label, spaces: spaces, tabs: tabs, folders: folders, splits: splits, rules: rules,
          from_archive: archived, recreated: recreated)
}

@Test func deletedProfileCountsOmitZeroRows() {
    #expect(keptProfile("Work").details(shared: false).isEmpty)
    #expect(keptProfile("Work", spaces: 1, splits: 1, archived: 1).details(shared: false) ==
        ["1 space · 1 split view", "1 item will move from Archive into the new profile."])
    let many = keptProfile("Work", spaces: 3, tabs: 128, folders: 6, splits: 2, rules: 4, archived: 12, recreated: 2)
    #expect(many.details(shared: true) == [
        "3 spaces · 128 tabs · 6 folders · 2 split views · 4 link rules",
        "12 items will move from Archive into the new profile.",
        "2 items deleted on other Macs will be shared again.",
        "Will appear as a new profile on every Mac. This Mac keeps its profile and sign-ins."
    ])
}

@Test func deletedProfilesReplaceOnlyTheirOwnBlockers() {
    let catalog = SyncReview.Catalog(profiles: [])
    let newer = "Some changes need a newer version of Ararat. Update Ararat on both Macs and try again."
    let work = "Work (Profile 1) was deleted from sync. Choose Review Later to keep your local data.\n\nOnly if you also want to delete Work (Profile 1) on this Mac: details"
    let last = "“Work (Profile 2)” was deleted from sync. To keep it on this Mac, choose Review Later."
    func review(_ blockers: [String], missing: [String] = []) -> SyncReview {
        SyncReview(mapping_options: .init(local: catalog, shared: catalog), profiles: [:], missing: missing, summary: [],
                   questions: [], oversized: [], blockers: blockers,
                   kept_profiles: ["b": keptProfile("Work (Profile 1)"), "a": keptProfile("Work (Profile 2)")])
    }
    #expect(review([work, last]).deletedProfiles.map(\.id) == ["b", "a"])
    #expect(review([work, last]).otherBlockers.isEmpty)
    #expect(review([work, last]).remaining == "Answer 2 questions to continue")
    #expect(review([work], missing: ["one"]).remaining == "Answer 2 questions to continue")
    #expect(review([work]).remaining == "Answer 1 question to continue")
    #expect(!review([work]).ready)
    #expect(review([work, newer]).otherBlockers == [newer])
    #expect(review([work, newer]).remaining == nil)
    #expect(review([]).ready && review([]).remaining == nil)
}

@Test func deletedProfileChoicesKeepIssuedIdentities() throws {
    let returned = #"{"kept":{"old":"new","second":"other"},"profiles":{"mine":"live"},"directories":{},"inputs":{"kept":"digest"},"values":[],"keep_local":[]}"#
    var choices = try JSONDecoder().decode(SyncSettingsChoices.self, from: Data(returned.utf8))
    let sent = try JSONSerialization.jsonObject(with: Data(choices.json().utf8)) as? NSDictionary
    #expect(try sent == JSONSerialization.jsonObject(with: Data(returned.utf8)) as? NSDictionary)
    choices.share(deleted: "third", shared: true)
    #expect(choices.kept == ["old": "new", "second": "other", "third": ""])
    choices.share(deleted: "old", shared: false)
    #expect(choices.kept == ["second": "other", "third": ""])
    choices.pair(shared: "live", local: "second")
    #expect(choices.kept == ["third": ""] && choices.profiles == ["second": "live"])
    choices.share(deleted: "third", shared: false)
    #expect(try !choices.json().contains("kept"))
}

@Test func onlyOnThisMacShowsConditionsBeyondTheNameLimit() throws {
    let name = "Contains \(String(repeating: "x", count: 512)), Equals second.test → Work"
    let data = """
    {"key":{"kind":"routing_rule","schema":1,"id":"route"},"name":"\(name)","kind":"Link rule","kept":false}
    """
    let row = try JSONDecoder().decode(LocalSyncRow.self, from: Data(data.utf8))
    #expect(row.label == "Link rule · \(name)")
}

@Test @MainActor func onlyOnThisMacGroupsRowsAndCancelsSharing() throws {
    let data = """
    {"approval":"review","rows":[
        {"key":{"kind":"item","schema":1,"id":"one"},"name":"Plan","kind":"Tab","url":"https://plan.test/","space":"a","group":"Work","kept":false,"replaces_name":"Draft","replaces_url":"https://draft.test/"},
        {"key":{"kind":"item","schema":1,"id":"two"},"name":"Notes","kind":"Folder","space":"a","group":"Work","kept":true},
        {"key":{"kind":"space","schema":1,"id":"b"},"name":"Home","kind":"Space","space":"b","group":"Home","kept":true}
    ]}
    """
    let review = try JSONDecoder().decode(LocalSyncReview.self, from: Data(data.utf8))
    let list = LocalSyncList(rows: review.rows)
    #expect(list.groups.map { $0.map(\.label) } == [["Space · Home"], ["Tab · Plan", "Folder · Notes"]])
    #expect(review.sending.map(\.url) == ["https://plan.test/"])
    #expect(review.sending.first?.replaces_name == "Draft")
    #expect(review.sending.first?.replaces_url == "https://draft.test/")
    #expect(review.staying.map(\.name) == ["Notes", "Home"])
    var sends = 0
    for response in [NSApplication.ModalResponse.alertSecondButtonReturn, .alertFirstButtonReturn] {
        review.confirm(review.sending.map(\.key), presentSheet: { alert, complete in
            #expect(alert.buttons.map(\.title) == ["Include Again", "Cancel"])
            complete(response)
        }) { sends += 1 }
        #expect(sends == (response == .alertFirstButtonReturn ? 1 : 0))
    }
    let message = "Items changed. Review them again before sharing."
    #expect(LocalSyncReview.failure(CoreError.Store(message: message)).informativeText == message)
}

@Test func syncDiagnosticsGiveAdviceWithoutInternalTerms() throws {
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
    let review = try String(contentsOf: root.appendingPathComponent("docs/reviews/2026-12-28-sync-words.ja.md"), encoding: .utf8)
    let terms = /(?i)\b(pins?|pinned|fence[ds]?|incarnations?|writers?|rosters?|epochs?|checkpoints?|manifests?|journals?|handoffs?|anchors?|lineages?)\b/
    let diagnostics = Set(review.matches(of: /\| `([^`\n]+)` \| G[1-5] \|/).map { String($0.1) })
    #expect(diagnostics.count >= 210)
    for reason in diagnostics {
        let store = try #require(CoreError.Store(message: reason).storeMessage)
        let sync = try #require(CoreError.Sync(message: reason, kind: .other).storeMessage)
        for text in [store, sync, SyncSettingsPane.statusMessage(reason), SyncSettingsPane.statusMessage(reason, pairing: true)] {
            #expect(!text.isEmpty && text.firstMatch(of: terms) == nil, "\(reason) → \(text)")
        }
    }
    let core = "core/ararat-core/src/"
    let ffi = "core/ararat-ffi/src/"
    var files = [core + "storage.rs", ffi + "lib.rs", ffi + "sync_actions.rs", "macos/Sources/AraratKit/WorkspaceSync.swift"]
    for directory in [core + "sync/", ffi + "sync_actions/"] {
        let paths = try FileManager.default.subpathsOfDirectory(atPath: root.appendingPathComponent(directory).path)
        files += paths.filter { $0.hasSuffix(".rs") && !$0.contains("test") }.map { directory + $0 }
    }
    for file in files {
        let source = try String(contentsOf: root.appendingPathComponent(file), encoding: .utf8)
        for match in source.matches(of: /(?:invalid|StoreError(?:::new)?|Self|\.Store)\s*\(\s*(?:message: )?"([^"\n]+)"/) {
            let reason = String(match.1)
            if reason.firstMatch(of: terms) != nil {
                #expect(diagnostics.contains(reason), "Review the new sync message in \(file) and add it to the table: \(reason)")
            }
        }
    }
    for (reason, advice) in [
        ("Stale sync journal", "Reopen Sync settings"),
        ("Missing pairing pin", "Create a new invitation"),
        ("Missing recovery journal", "Check your recovery phrase"),
        ("Different independent writer", "Check Devices on another Mac"),
        ("Damaged sync journal", "contact support")
    ] {
        #expect(SyncSettingsPane.statusMessage(reason).contains(advice))
    }
    for advice in ["Restore the missing profile folder “Writer” in User Data, then click Retry.",
                   "Items changed. Review them again before sharing.",
                   "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check.",
                   "This Mac could not open the group's recovery data. Update Ararat on all your Macs, then try again."] {
        #expect(CoreError.Store(message: advice).storeMessage == advice)
        #expect(SyncSettingsPane.statusMessage(advice) == advice)
    }
}
