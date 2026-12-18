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
        ("Relay returned HTTP 401", "refused"), ("Relay returned HTTP 403", "refused"),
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

@Test func unclassifiedProfileFailureDoesNotOfferRetry() {
    var status = WorkspaceSyncStatus()
    status.active = true
    status.progress = "Up to date"
    status.error = "Could not create an empty profile."
    #expect(!status.canRetry)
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
    #expect(!status.canRetry)
    for kind in [SyncFailureKind.temporaryNetwork, .temporaryDatabase] {
        status.recordFailure(CoreError.Sync(message: "changed wording", kind: kind))
        #expect(status.canRetry)
        status.retryAt = Date.distantFuture
        #expect(!status.canRetry)
        status.retryAt = nil
    }
    for error in ["Relay returned HTTP 401", "Relay returned HTTP 403", "Relay returned HTTP 409",
                  "Relay returned HTTP 429", "Relay returned HTTP 507", "Invalid signature"] {
        status.error = error
        #expect(!status.canRetry)
        #expect(status.connectionStatus != "Review unsent edits")
    }
    status.recordFailure(CoreError.Sync(message: "Relay request failed", kind: .other))
    #expect(!status.canRetry)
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

@Test func syncDiscardConfirmationIdentifiesEveryEffect() {
    let tab = SyncHeldItem(kind: "item", id: "a", label: "Work › Research", address: "https://example.test",
                           sharedName: nil, sharedPlace: nil, deleted: false)
    let single = SyncDiscardConfirmation(group: SyncHeldEdit(id: "g", items: [tab], detached: false, reason: ""))
    #expect(single.introduction == nil)
    #expect(single.title == "Discard this local edit?")
    #expect(single.result(tab).contains("will be removed"))
    #expect(single.warning == "You can’t undo this.")
    var moved = tab
    moved.id = "b"
    moved.sharedPlace = "Archive"
    moved.sharedName = "Research"
    let restored = SyncDiscardConfirmation(group: SyncHeldEdit(id: "m", items: [moved], detached: false, reason: ""))
    #expect(restored.result(moved) == "“Research” will return to Archive on this Mac.")
    #expect(restored.warning == "Other Macs won’t change. You can’t undo this.")
    var renamed = moved
    renamed.sharedName = "Research 2"
    renamed.sharedPlace = "Work"
    let peer = SyncDiscardConfirmation(group: SyncHeldEdit(id: "r", items: [renamed], detached: false, reason: ""))
    #expect(peer.result(renamed) == "“Research 2” will return to Work on this Mac.")
    renamed.sharedName = "Research › 2"
    renamed.sharedPlace = "Work › Papers"
    #expect(peer.result(renamed) == "“Research › 2” will return to Work › Papers on this Mac.")
    var deleted = moved
    deleted.id = "c"
    deleted.deleted = true
    let group = SyncHeldEdit(id: "h", items: [tab, moved, deleted], detached: false, reason: "")
    let multiple = SyncDiscardConfirmation(group: group)
    #expect(multiple.action == "Discard 3 Local Edits")
    #expect(multiple.result(moved).contains("In the group · Archive › Research"))
    #expect(multiple.result(deleted).contains("will reappear"))
    #expect(multiple.introduction == "This will undo all 3 edits shown below on this Mac.")
    #expect(multiple.warning == "Other Macs won’t change. You can’t undo this.")
    var gone = group
    gone.detached = true
    #expect(SyncDiscardConfirmation(group: gone).result(moved) == moved.label)
}
