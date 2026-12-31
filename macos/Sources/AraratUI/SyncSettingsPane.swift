import AppKit
import AraratKit
import CoreImage.CIFilterBuiltins
import LocalAuthentication
import SwiftUI

struct SyncRecordKey: Codable, Hashable, Sendable {
    let kind: String
    let schema: UInt32
    let id: String
}

struct SyncSettingsChoices: Codable, Sendable {
    struct Resolution: Codable, Sendable {
        let key: SyncRecordKey
        let field: String
        let choice: String
    }

    struct Answer: Codable, Sendable {
        let key: SyncRecordKey
        let field: String
        let text: String
    }

    var kept: [String: String]?
    var profiles: [String: String] = [:]
    var directories: [String: String] = [:]
    var inputs: [String: String] = [:]
    var answers: [Answer] = []
    var values: [Resolution] = []
    var keepLocal: Set<SyncRecordKey> = []

    enum CodingKeys: String, CodingKey {
        case kept, profiles, directories, values, inputs
        case keepLocal = "keep_local"
    }

    mutating func resolve(key: SyncRecordKey, field: String, choice: String) {
        values.removeAll { $0.key == key && $0.field == field }
        values.append(.init(key: key, field: field, choice: choice))
    }

    mutating func exclude(_ record: OversizedRecord) {
        if record.allowed { keepLocal.insert(record.key) }
    }

    mutating func answer(_ questions: [SyncReview.Question], _ choice: String) {
        guard let first = questions.first else { return }
        let side = choice == "Local" ? "this Mac" : "other Macs"
        let text: String
        if first.field == "kind.url" {
            if choice == "KeepBoth" {
                let keys = Set(questions.map(\.key))
                answers.removeAll { $0.field == "title" && keys.contains($0.key) }
                values.removeAll { $0.field == "title" && keys.contains($0.key) }
            }
            text = Self.pages(choice, questions.count)
        } else {
            let value = choice == "Local" ? first.local : first.shared
            text = "\(first.result): \(value) (\(side))"
        }
        answers.append(Answer(key: first.key, field: first.field, text: text))
        for question in questions { resolve(key: question.key, field: question.field, choice: choice) }
    }

    private static func pages(_ choice: String, _ count: Int) -> String {
        let side = choice == "KeepBoth" ? "both" : choice == "Local" ? "this Mac" : "other Macs"
        return "Pages: \(side), \(count) \(count == 1 ? "tab" : "tabs")"
    }

    mutating func reopen(_ answer: Answer) {
        answers.removeAll { $0.field == answer.field && (answer.field == "kind.url" || $0.key == answer.key) }
        values.removeAll { $0.field == answer.field && (answer.field == "kind.url" || $0.key == answer.key) }
    }

    mutating func share(deleted: String, shared: Bool) {
        var next = kept ?? [:]
        next[deleted] = shared ? "" : nil
        kept = next.isEmpty ? nil : next
    }

    mutating func pair(shared: String, local: String?) {
        profiles = profiles.filter { $0.value != shared }
        directories[shared] = nil
        if let local {
            profiles[local] = shared
            share(deleted: local, shared: false)
        } else {
            directories[shared] = SyncProfileDirectory.newName()
        }
        inputs.removeAll()
        answers.removeAll()
        values.removeAll()
        keepLocal.removeAll()
    }

    static func restored(_ preview: SyncInitialPreview, answers: Data?) throws -> Self {
        struct Review: Decodable { var choices: SyncSettingsChoices }
        var result = try JSONDecoder().decode(Review.self, from: Data(preview.previewJson.utf8)).choices
        let rows = answers.flatMap { try? JSONDecoder().decode([Answer].self, from: $0) } ?? []
        let pages = Dictionary(grouping: result.values.filter { $0.field == "kind.url" }, by: \.choice)
        result.answers = result.values.compactMap { value in
            if value.field == "kind.url" {
                guard let group = pages[value.choice], group.first?.key == value.key else { return nil }
                return Answer(key: value.key, field: value.field, text: Self.pages(value.choice, group.count))
            }
            return rows.first { $0.key == value.key && $0.field == value.field }
        }
        return result
    }

    func json() throws -> String {
        String(decoding: try JSONEncoder().encode(self), as: UTF8.self)
    }
}

@MainActor
protocol RecoveryPhraseAuthentication: AnyObject {
    func availability() -> (available: Bool, error: Error?)
    func authenticate(reply: @escaping @Sendable (Bool, Error?) -> Void)
    func invalidate()
}

extension LAContext: RecoveryPhraseAuthentication {
    func availability() -> (available: Bool, error: Error?) {
        var error: NSError?
        let available = canEvaluatePolicy(.deviceOwnerAuthentication, error: &error)
        return (available, error)
    }

    func authenticate(reply: @escaping @Sendable (Bool, Error?) -> Void) {
        evaluatePolicy(.deviceOwnerAuthentication, localizedReason: "Show the sync recovery phrase", reply: reply)
    }
}

@MainActor
final class SyncSettingsModel: ObservableObject {
    @Published var status = WorkspaceSyncStatus() {
        didSet {
            if case .loadFailed = phraseReveal, status.lastVerified != oldValue.lastVerified || status.rotation != oldValue.rotation {
                phraseReveal = .idle
            }
            clearOperationWait()
        }
    }
    @Published private var running = false {
        didSet { clearOperationWait() }
    }
    private func clearOperationWait() {
        if case .waitingForOperation = phraseReveal, !operationBusy { phraseReveal = .idle }
    }
    private var operationBusy: Bool { running || status.restoreBusy }
    var busy: Bool { operationBusy || phraseReveal.inProgress }
    @Published var error: String?
    @Published var preview: SyncInitialPreview? {
        didSet { if preview == nil { reviewNotice = nil } }
    }
    private(set) var reviewNotice: String?
    private static let fieldRefocusDelay = 0.5
    lazy var announceReview: @MainActor (String) -> Void = { [weak self] in
        ToastPresentation.announce($0, from: self?.windowAnchor)
    }
    lazy var announceOperation: @MainActor (String, NSAccessibilityPriorityLevel) -> Void = { [weak self] in
        ToastPresentation.announce($0, from: self?.windowAnchor, priority: $1)
    }
    @Published var choices = SyncSettingsChoices()
    @Published var oversized: [OversizedRecord] = []
    @Published var localRows: [LocalSyncRow] = []
    @Published var provision: (SyncProvision, SyncDeployment)?
    @Published var invite: WorkspaceSyncInvite?
    @Published var pairApproval: String?
    @Published var pairing = false
    @Published var phrase: (words: String, notice: Data?)?
    @Published var replacement: WorkspaceSync.Replacement?
    @Published var rootMode: RootMode?
    fileprivate weak var windowAnchor: NSView?

    enum RootMode: Hashable { case create, restart, pairing, recovery, newPhrase }
    enum PhraseReveal {
        case idle
        case authenticating(UUID, RecoveryPhraseAuthentication)
        case reading(UUID)
        case failed(String)
        case loadFailed(String, syncRequired: Bool)
        case waitingForOperation

        var inProgress: Bool {
            switch self {
            case .authenticating, .reading: true
            case .idle, .failed, .loadFailed, .waitingForOperation: false
            }
        }
    }
    @Published private(set) var phraseReveal: PhraseReveal = .idle
    private let makePhraseAuthentication: @MainActor () -> RecoveryPhraseAuthentication
    private let observerID = UUID()
    let sync: WorkspaceSync

    init(sync: WorkspaceSync, makePhraseAuthentication: @escaping @MainActor () -> RecoveryPhraseAuthentication = { LAContext() }) {
        self.sync = sync
        self.makePhraseAuthentication = makePhraseAuthentication
    }

    func attach() {
        sync.observe(id: observerID) { [weak self] event in
            guard let self else { return }
            switch event {
            case .status(let status):
                if status.recoverySelection == nil && (self.status.recoverySelection != nil || status.canSetUp || status.recovery == .pending || status.recovery == .retired || status.error == WorkspaceSyncStatus.keysReturned) {
                    self.preview = nil
                }
                if let message = status.operationMessage, message != self.status.operationMessage {
                    self.announceOperation(message, .medium)
                } else if self.status.operationMessage != nil && status.operationMessage == nil {
                    self.announceOperation(status.connectionStatus, .medium)
                }
                if let error = status.error, error != self.status.error, error != status.operationMessage,
                   status.rotationLimit == nil, status.changingGroup {
                    self.announceOperation(SyncSettingsPane.statusMessage(error, groupChange: true, rotating: status.rotating, automatic: status.retriesAutomatically), .medium)
                }
                if (status.recovery == .installed || status.recovery == .cancelled || status.recovery == .retired) && self.status.recovery != status.recovery ||
                    status.canRejoin && !self.status.canRejoin {
                    self.rootMode = nil
                }
                self.status = status
                if status.active && status.damage == nil { self.refreshLocalRows() }
            case .preview(let preview, let answers, let changed):
                do {
                    self.choices = try SyncSettingsChoices.restored(preview, answers: answers)
                    if changed, self.reviewNotice == nil {
                        let choices = self.choices
                        let kept = choices.kept != nil || !choices.profiles.isEmpty || !choices.directories.isEmpty ||
                            !choices.values.isEmpty || !choices.keepLocal.isEmpty
                        let notice = WorkspaceSyncStatus.changedReview + (kept ? " Answers that still apply were kept." : "")
                        self.reviewNotice = notice
                        self.announceReview(notice)
                    }
                    self.preview = preview
                } catch {
                    self.preview = nil
                    self.error = "Could not read the saved answers. Open Review Workspace Merge to try again."
                }
            case .sponsorApproval(let device), .joinApproval(let device): pairApproval = device
            case .pairingFinished: closePairing()
            case .phraseCreated:
                if rootMode == .restart { rootMode = nil; provision = nil; replacement = nil; error = nil }
                if windowAnchor?.window?.isVisible == true { revealPhrase() }
            }
        }
    }

    func detach() {
        closePhraseReveal()
        sync.observe(id: observerID, nil)
        if rootMode == .recovery || rootMode == .newPhrase {
            sync.perform({ $0.discardRecoveryInput() }) { _ in }
            rootMode = nil
        }
    }

    func run<T: Sendable>(_ action: @escaping @Sendable (WorkspaceSync) throws -> T,
                          accept: @escaping @MainActor (T) -> Void = { _ in }) {
        guard !busy else { return }
        running = true
        error = nil
        sync.perform(action) { [weak self] result in
            guard let self else { return }
            self.running = false
            switch result {
            case .success(let value): accept(value)
            case .failure(let error): self.failed(error)
            }
        }
    }

    func refreshLocalRows() {
        sync.perform({ try LocalSyncRow.load($0) }) { [weak self] result in
            do { self?.localRows = try result.get() }
            catch { self?.error = (error as? CoreError)?.storeMessage ?? error.localizedDescription }
        }
    }

    func includeAgain(_ keys: [SyncRecordKey]) {
        guard let window = windowAnchor?.window else { return }
        LocalSyncReview.present(keys, sync: sync, in: window) { [weak self] in self?.refreshLocalRows() }
    }

    func beginCreation(_ mode: RootMode, deployment: SyncDeployment? = nil) {
        provision = nil
        rootMode = mode
        choices = SyncSettingsChoices()
        run({ sync in
            (try JSONDecoder().decode([OversizedRecord].self, from: Data(sync.preflight().utf8)), try LocalSyncRow.load(sync))
        }) { result in
            (self.oversized, self.localRows) = result
            if self.oversized.isEmpty, let deployment { self.createRequest(deployment) }
        }
    }

    var canRequestApproval: Bool {
        oversized.allSatisfy { rootMode == .create && $0.allowed && choices.keepLocal.contains($0.key) }
    }

    func createRequest(_ deployment: SyncDeployment) {
        let restart = rootMode == .restart
        let choices = self.choices
        run({ sync in
            if restart { return try sync.prepareNewGroup(deployment: deployment) }
            return try sync.prepareCreate(deployment: deployment, choices: choices.json())
        }) { self.provision = ($0, deployment) }
    }

    private func failed(_ error: Error) {
        if error is WorkspaceSync.ReplacementRequired { return }
        let message = (error as? CoreError)?.storeReason ?? error.localizedDescription
        if rootMode == .restart && message == "Resolve preflight exclusions before creating a group." {
            beginCreation(.restart)
            return
        }
        if (rootMode == .newPhrase && message != "Recovery phrase rejected") || message == "Finish the pending recovery first" { rootMode = nil }
        if message == "Finish the pending recovery first", status.error == WorkspaceSyncStatus.alreadyJoined { return }
        if status.operationMessage == WorkspaceSyncStatus.devicesChanged,
           SyncIssue(message) == .rotationReview { return }
        self.error = message
        guard message != status.error else { return }
        let announcement = operationMessage(message)
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.fieldRefocusDelay) { [weak self] in
            guard let self, self.error == message else { return }
            self.announceOperation(announcement, .high)
        }
    }

    func operationMessage(_ message: String) -> String {
        if rootMode == .create && message == "Relay returned HTTP 409" {
            return "This sync server already has a group. Pair with a Mac in that group, or ask the operator to set up a new generation."
        }
        if rootMode == .restart && (message == "Relay returned HTTP 409" || message == "Relay generation changed") {
            return "Check the deployment generation. If it already has a group, the operator must set up a new generation."
        }
        return SyncSettingsPane.statusMessage(message, pairing: status.resumingPairing || pairing,
            groupChange: status.active || status.changingGroup || rootMode == .recovery || rootMode == .newPhrase || status.recoverySelection != nil, rotating: status.rotating)
    }

    func cancelRecovery() {
        guard !busy, status.canCancelRecovery else { return }
        running = true
        error = nil
        Task {
            defer { running = false }
            do { try await sync.cancelRecovery() }
            catch { failed(error) }
        }
    }

    func openRestore(_ notice: SyncRestoreNotice, using open: (String, @escaping (Bool) -> Void) -> Void) {
        guard !busy, let url = notice.openableURL, sync.beginRestore(notice) else { return }
        open(url) { [sync] opened in
            sync.finishRestore(notice, all: false, opened: opened)
        }
    }

    func dismissRestore(_ notice: SyncRestoreNotice, all: Bool) {
        guard !busy, sync.beginRestore(notice) else { return }
        sync.finishRestore(notice, all: all)
    }

    func revealPhrase() {
        guard !phraseReveal.inProgress, phrase == nil else { return }
        let context = makePhraseAuthentication()
        let availability = context.availability()
        guard availability.available else {
            phraseAuthenticationFailed(availability.error)
            return
        }
        let id = UUID()
        phraseReveal = .authenticating(id, context)
        context.authenticate { [weak self] valid, error in
            DispatchQueue.main.async {
                guard let self, case .authenticating(let request, _) = self.phraseReveal, request == id else { return }
                guard valid else {
                    self.phraseAuthenticationFailed(error)
                    return
                }
                self.readPhrase(id: id)
            }
        }
    }

    private func phraseAuthenticationFailed(_ error: Error?) {
        phraseReveal = .failed(error?.localizedDescription ?? "This Mac can’t authenticate you.")
    }

    private func readPhrase(id: UUID) {
        guard !operationBusy else {
            phraseReveal = .waitingForOperation
            return
        }
        phraseReveal = .reading(id)
        sync.perform({ try $0.showPhrase() }) { [weak self] result in
            guard let self, case .reading(let request) = self.phraseReveal, request == id else { return }
            switch result {
            case .success(let phrase):
                self.phrase = phrase
                self.phraseReveal = .idle
            case .failure(let error):
                let reason = (error as? CoreError)?.storeMessage ?? error.localizedDescription
                let message = self.operationMessage(reason)
                self.phraseReveal = .loadFailed(message, syncRequired: reason == "Finish syncing before showing the recovery phrase")
                self.announceOperation(message, .medium)
            }
        }
    }

    func cancelPhraseAuthentication() {
        guard case .authenticating(_, let context) = phraseReveal else { return }
        phraseReveal = .failed("Authentication canceled.")
        context.invalidate()
    }

    func closePhraseReveal() {
        let previous = phraseReveal
        phraseReveal = .idle
        if case .authenticating(_, let context) = previous { context.invalidate() }
        phrase = nil
    }

    func repair(_ damage: SyncLocalDamage) {
        closePhraseReveal()
        run { try $0.repairSync(damage) }
    }

    func finishPhrase(saved: Bool) {
        guard saved, !busy, let phrase else { return }
        self.phrase = nil
        if let hash = phrase.notice { run { try $0.phraseSeen(hash) } }
    }

    func approvePairing() {
        run({ try $0.approvePairing() }) {
            if self.status.approvalNotice == nil { self.pairApproval = nil }
        }
    }

    func closePairing() {
        pairing = false
        invite = nil
        pairApproval = nil
    }

    func refreshPreview(_ next: SyncSettingsChoices) {
        run({ try $0.refreshPreview(choices: next.json(), answers: JSONEncoder().encode(next.answers)) })
    }

    func reviewLater(restartWithPhrase: Bool = false) {
        let cancel = restartWithPhrase && (status.resumingPairing || pairing)
        run({ sync in
            if cancel { try sync.cancelPairing() }
            sync.closePreview()
        }) {
            if restartWithPhrase {
                self.closePairing()
                self.rootMode = .recovery
            }
            self.preview = nil
            self.choices = SyncSettingsChoices()
        }
    }

    func approvePreview(removal: WorkspaceSyncStatus.Removal? = nil) {
        guard let preview else { return }
        let choices = choices
        reviewNotice = nil
        run({ try $0.approvePreview(preview, choices: choices.json(), removal: removal) }) {
            if self.preview == preview && self.reviewNotice == nil { self.preview = nil }
        }
    }
}

extension WorkspaceSyncStatus {
    var changingGroup: Bool { recovery.blocksSync || rotating || replacing }
}

struct SyncConnectionStatus: View {
    let status: WorkspaceSyncStatus
    var reviewedEdits: UInt64?

    var body: some View {
        Label(status.connectionStatus, systemImage: status.active ? "arrow.triangle.2.circlepath" : "pause.circle")
            .font(.headline)
            .textSelection(.enabled)
        if let pending = status.pending {
            let held = pending.blocked + pending.oversized + pending.dependent
            let queued = reviewedEdits ?? pending.queued
            if queued > 0 {
                let waiting = status.waitingEdits(queued)
                Text(waiting).background { SettingsMarker(id: "sync-waiting-edits", text: waiting) }
            }
            if pending.sealed > 0 && reviewedEdits == nil {
                let sealed = pending.sealed == 1 ? "1 edit waiting for confirmation" : "\(pending.sealed) edits waiting for confirmation"
                Text(sealed).background { SettingsMarker(id: "sync-sealed-edits", text: sealed) }
            }
            if status.stalled && status.canRetry && pending.first != nil {
                Text("Ararat tried several times. Your edits stay on this Mac. Choose Retry, and update Ararat on all your Macs if it happens again.")
            }
            if held > 0 {
                Text(held == 1 ? "1 edit held on this Mac" : "\(held) edits held on this Mac")
                    .fontWeight(.medium)
                if pending.blocked > 0 && !pending.paused {
                    Text("Some edits need a newer version of Ararat. They stay on this Mac until you update Ararat here and choose what to send. Other edits are still sent.")
                } else if !pending.paused {
                    Text("Other edits are still sent.")
                }
                ForEach(pending.examples.indices, id: \.self) { index in
                    Text(verbatim: pending.examples[index]).textSelection(.enabled)
                }
                if held > UInt64(pending.examples.count) {
                    Text("And \(held - UInt64(pending.examples.count)) more")
                }
            }
        }
        if let error = status.error, status.rotationLimit == nil, error != status.operationMessage {
            let waiting = status.connectionStatus == "Waiting to send" ||
                status.active && (error == "Relay request failed" || error == "Relay returned HTTP 429")
            let reason = switch status.failureKind {
            case .relayBusy where status.retriesAutomatically:
                "The sync server is busy. Ararat will retry automatically."
            case _ where status.retriesAutomatically && error == "Relay request failed":
                "Can’t reach the sync server. Ararat will retry automatically."
            default: SyncSettingsPane.statusMessage(error, pairing: status.resumingPairing, groupChange: status.changingGroup, rotating: status.rotating, automatic: status.retriesAutomatically)
            }
            Text(verbatim: reason).foregroundStyle(waiting || status.rejected || status.stalled ? Color.primary : Color.red).textSelection(.enabled)
                .background { SettingsMarker(id: "sync-error", text: reason) }
        }
        if let last = status.lastVerified {
            Text("Last checked \(last.formatted())").foregroundStyle(.secondary)
        }
    }
}

extension SyncRestoreNotice {
    var heading: String {
        switch reason {
        case .localExpiry: "Tab expired in Archive"
        case .automaticReset: "Tab lost during sync"
        case .localClear: "Tab permanently deleted"
        case .remoteDeletion: url == nil ? "Folder deleted on another Mac" : "Tab deleted on another Mac"
        case .pageAlreadyOpen: "Page already open on this Mac"
        case .retryDeadline: "Restore not completed"
        }
    }

    var message: String {
        switch reason {
        case .localExpiry: "“\(title)” expired in Archive on this Mac before your change was sent."
        case .automaticReset: "“\(title)” was lost during sync before this Mac could send your changes."
        case .localClear: "“\(title)” was already being deleted from Archive when you restored it."
        case .remoteDeletion: "“\(title)” was deleted on another Mac before your change was sent."
        case .pageAlreadyOpen: "Another Mac deleted the original tab. Its previous name was “\(title)”."
        case .retryDeadline: "“\(title)” couldn’t be restored. Ararat stopped trying to send restores from this Mac after 23 days."
        }
    }

    var selectableURL: String? {
        guard let url, !url.isEmpty else { return nil }
        return url
    }

    var openableURL: String? {
        guard reason != .pageAlreadyOpen else { return nil }
        guard let url, url.first?.isWhitespace == false, !url.contains(where: \.isNewline),
              let address = URL(string: url),
              let scheme = address.scheme?.lowercased(), scheme == "https" || scheme == "http",
              let host = address.host, !host.isEmpty else { return nil }
        return url
    }
}

extension SyncResetReview {
    var heading: String { "Sync stopped on this Mac" }
    var message: String {
        reason == .clockConflict ? "Ararat can’t confirm when this Mac last synced." :
            "Ararat can’t verify the changes made while this Mac was away."
    }

    struct Choice {
        let detail: String
        let title: String
        let button = "Match Other Macs…"
        let cancel = "Cancel"
        let body: String?
        let confirm: String
    }

    var choice: Choice {
        if edits == 0 {
            return Choice(detail: "To continue, match your other Macs.", title: "Match your other Macs?",
                          body: nil, confirm: "Match")
        }
        let detail = edits == 1
            ? "This Mac has 1 local edit that hasn’t been sent. To continue, discard it and match your other Macs."
            : "This Mac has \(edits) local edits that haven’t been sent. To continue, discard them and match your other Macs."
        let title = edits == 1 ? "Discard 1 local edit and match your other Macs?" : "Discard \(edits) local edits and match your other Macs?"
        return Choice(detail: detail, title: title,
                      body: "This Mac will be updated to match your other Macs. The discarded edits can’t be recovered.",
                      confirm: "Discard and Match")
    }
}

private struct PhraseRevealStatus: View {
    @ObservedObject var model: SyncSettingsModel

    var body: some View {
        switch model.phraseReveal {
        case .authenticating:
            HStack {
                ProgressView("Waiting for authentication…").controlSize(.small)
                Button("Cancel", action: model.cancelPhraseAuthentication)
                    .accessibilityLabel("Cancel recovery phrase authentication")
            }
        case .reading:
            ProgressView("Loading the recovery phrase…").controlSize(.small)
        case .waitingForOperation:
            Text("Wait for the current sync operation to finish, then choose Show Recovery Phrase again.")
        case .failed(let reason):
            Text(verbatim: reason).foregroundStyle(.red).textSelection(.enabled)
        case .loadFailed(let message, let syncRequired):
            Text(verbatim: message).foregroundStyle(.red).textSelection(.enabled)
            if syncRequired {
                Button("Sync Now") { model.run { $0.retry() } }
                    .disabled(model.busy || model.status.receiving)
            }
        case .idle:
            EmptyView()
        }
    }
}

private struct PhraseSheet: ViewModifier {
    @ObservedObject var model: SyncSettingsModel
    var enabled = true
    @State private var phraseStored = false

    func body(content: Content) -> some View {
        content.sheet(isPresented: Binding(get: { enabled && model.phrase != nil }, set: { if !$0 { model.phrase = nil } })) {
            VStack(alignment: .leading, spacing: 16) {
                Text("Recovery phrase").font(.title2)
                Text("Store these 24 words somewhere you can access if you lose every synced Mac.")
                if let phrase = model.phrase {
                    Text(phrase.words).font(.system(.body, design: .monospaced)).textSelection(.disabled)
                        .accessibilityIdentifier("sync-recovery-words")
                }
                Toggle("I saved all 24 words in order", isOn: $phraseStored)
                Button("Done") { model.finishPhrase(saved: phraseStored) }
                    .disabled(!phraseStored || model.busy).keyboardShortcut(.defaultAction)
            }
            .padding(24).frame(width: 480)
            .onDisappear { phraseStored = false }
        }
    }
}

struct SyncRepairConfirmation: View {
    @ObservedObject var model: SyncSettingsModel
    let damage: SyncLocalDamage
    let close: () -> Void

    var body: some View {
        SyncDeviceConfirmation(title: "Repair sync on this Mac?", action: "Repair", destructive: damage != .position, confirm: {
            close()
            model.repair(damage)
        }, cancel: {
            close()
            model.closePhraseReveal()
        }) {
            Text(verbatim: damage.message)
            if let notice = damage.phraseNotice(saved: model.status.phraseSaved) {
                Text(verbatim: notice).background { SettingsMarker(id: "sync-repair-phrase-notice", text: notice) }
                if model.status.phraseSaved {
                    Button("Show Recovery Phrase", action: model.revealPhrase)
                        .disabled(model.busy || model.status.receiving)
                        .background { SettingsMarker(id: "sync-repair-phrase") }
                    PhraseRevealStatus(model: model)
                }
            }
            Text(verbatim: damage.consequence)
        }
        .modifier(PhraseSheet(model: model))
    }
}

struct SyncSettingsPane: View {


    private struct WindowAnchor: NSViewRepresentable {
        let model: SyncSettingsModel
        func makeNSView(context: Context) -> NSView { NSView() }
        func updateNSView(_ view: NSView, context: Context) { model.windowAnchor = view }
    }

    @StateObject private var model: SyncSettingsModel
    private static let defaultServer = defaultSyncDeployment()
    @State private var customServer = false
    @State private var origin = ""
    @State private var generation = ""
    @State private var operatorKey = ""
    @State private var pairingLink = ""
    @State private var copied = ""
    @State private var pairingCode = ""
    @State private var confirmation: SyncResetReview?
    @State private var modal: Confirmation?
    @State private var confirmPairingExit = false
    @State private var confirmNewGroup = false
    @State private var words = ""
    @State private var recoveryList: SyncDeviceList?
    @State private var lost: Set<Data> = []
    @State private var relatedReview: SyncRemoval?
    @State private var keep: Set<Data> = []
    @State private var finalList = false

    private let openTab: ((String, @escaping (Bool) -> Void) -> Void)?

    init(sync: WorkspaceSync, openTab: ((String, @escaping (Bool) -> Void) -> Void)?) {
        self.init(model: SyncSettingsModel(sync: sync), openTab: openTab)
    }

    init(model: @autoclosure @escaping () -> SyncSettingsModel, openTab: ((String, @escaping (Bool) -> Void) -> Void)? = nil) {
        self.openTab = openTab
        _model = StateObject(wrappedValue: model())
    }

    var body: some View {
        VStack(alignment: .leading, spacing: SettingsMetrics.cardGap) {
            if let review = model.status.resetReview {
                card(review.heading) {
                    Text(verbatim: review.message)
                    Text(verbatim: review.choice.detail)
                    Button(review.choice.button) { confirmation = review }
                    if let error = model.error { Text(verbatim: model.operationMessage(error)) }
                }
            } else {
                statusCard
            }
            if let message = model.status.notRemovedMessage {
                let devices = model.status.notRemoved
                card("Sync") {
                    Text(verbatim: message)
                    if !model.status.recovery.blocksSync {
                        Button("OK") { model.run { try $0.dismissNotRemoved(devices) } }
                            .accessibilityHint(Text(verbatim: message))
                    }
                }
            }
            if let matched = model.status.matched {
                card("Sync") {
                    Text(verbatim: matched)
                    Button("OK") { model.run { try $0.dismissMatch() } }
                        .accessibilityHint(Text(verbatim: matched))
                }
            }
            if let notice = model.status.profileRemovals {
                card("Changes after a profile was deleted") {
                    Text(verbatim: notice.message).textSelection(.enabled)
                    Button("OK") { model.run { try $0.dismissProfileRemovals(through: notice.through) } }
                        .accessibilityHint(Text(verbatim: notice.message))
                }
            }
            if let error = model.status.profileRemovalsError {
                Text(verbatim: error).foregroundStyle(.red).textSelection(.enabled)
            }
            if model.status.showsArchiveExpiry {
                card("Archived tabs", disableWhenBusy: false) {
                    Text("Kept for 1 year")
                    Text("Tabs you archive from now on are removed from all your Macs after 1 year. Tabs already in Archive are kept.")
                        .foregroundStyle(.secondary)
                }
            }
            if model.status.restoreReadFailed {
                if let message = model.status.restoreReadMessage {
                    Text(verbatim: message).textSelection(.enabled)
                }
            } else if let notice = model.status.restoreNotice {
                card(notice.heading) {
                    if notice.count > 1 { Text("1 of \(notice.count)") }
                    Text(verbatim: notice.message).lineLimit(3).truncationMode(.middle).textSelection(.enabled)
                    if let url = notice.selectableURL {
                        Text(verbatim: url)
                            .lineLimit(1)
                            .truncationMode(.middle)
                            .textSelection(.enabled)
                            .help(Text(verbatim: url))
                            .accessibilityLabel(Text(verbatim: url))
                    }
                    if let error = model.status.restoreError {
                        Text(verbatim: error).foregroundStyle(.red).textSelection(.enabled)
                    }
                    HStack {
                        if let openTab, notice.openableURL != nil {
                            Button("Open in New Tab") { model.openRestore(notice, using: openTab) }
                                .accessibilityHint(Text(verbatim: notice.message))
                        }
                        Button("OK") { model.dismissRestore(notice, all: false) }
                            .accessibilityHint(Text(verbatim: notice.message))
                        if notice.count > 1 {
                            Button("Dismiss All") { model.dismissRestore(notice, all: true) }
                                .accessibilityHint("Dismisses all tab notices, including their titles and URLs.")
                        }
                    }
                }
            }
            if model.status.damage != nil { operations }
            else if model.status.recovery == .unavailable || model.status.resumingPairing && !model.status.setupAvailable {}
            else if model.rootMode == .restart && model.status.canStartNewGroup { setupCard }
            else if let preview = model.preview { previewCard(preview) }
            else if model.rootMode == .recovery || model.rootMode == .newPhrase { recoverySetup }
            else if model.status.recovery.blocksSync || model.status.rotating || model.status.rotation == .review || model.status.restoredWriter != nil { operations }
            else if model.status.setupAvailable && (!model.status.publishing || model.status.reviewingPublication) {
                card("First sync") {
                    Button("Review Workspace Merge") { model.run({ try $0.resumePreview() }) }
                        .disabled(model.status.receiving || model.status.resumingPairing && model.status.retryAt != nil)
                }
            }
            else if model.status.active {
                if !model.localRows.isEmpty && model.status.damage == nil {
                    card("Only on This Mac") {
                        Button("Include All Again…") { model.includeAgain(model.localRows.map(\.key)) }
                        LocalSyncList(rows: model.localRows, include: model.includeAgain)
                    }
                }
                deviceCard
            }
            else if (model.status.canSetUp || model.status.canRejoin) && !model.status.receiving {
                if model.status.updateNotice {
                    card("Sync was turned off by this update.") {
                        Text("This version of Ararat uses a new sync format. Your tabs, spaces and Archive on this Mac are unchanged.")
                        Text("To keep your Macs in sync, update Ararat on each Mac, then set up sync again.")
                        Button("OK") { model.run { try $0.dismissUpdateNotice() } }
                    }
                }
                setupCard
            }
            if model.status.damage == nil && (model.status.deployment != nil || model.status.groupID != nil) {
                card("Deployment details", disableWhenBusy: false) {
                    if let deployment = model.status.deployment {
                        LabeledContent("Sync server origin", value: deployment.origin)
                        LabeledContent("Deployment generation", value: WorkspaceSync.base64url(deployment.generation))
                        LabeledContent("Operator public key", value: WorkspaceSync.base64url(deployment.operator))
                    }
                    if let group = model.status.groupID {
                        let id = WorkspaceSync.base64url(group)
                        LabeledContent("Group ID", value: id)
                            .background { SettingsMarker(id: "sync-group-id", text: id) }
                    }
                }.textSelection(.enabled)
            }
            if model.status.canStartNewGroup && model.rootMode == nil && !model.pairing && model.preview == nil {
                Button("Start a New Sync Group…") { confirmNewGroup = true }
                    .disabled(model.busy)
                    .background { SettingsMarker(id: "sync-new-group", text: Self.newGroupConfirmation) }
                    .alert("Start a new sync group?", isPresented: $confirmNewGroup) {
                        Button("Continue", role: .destructive) {
                            let saved = model.status.deployment ?? Self.defaultServer
                            origin = saved.origin
                            operatorKey = WorkspaceSync.base64url(saved.operator)
                            generation = ""
                            customServer = false
                            model.beginCreation(.restart)
                        }
                        Button("Cancel", role: .cancel) {}
                    } message: { Text(verbatim: Self.newGroupConfirmation) }
            }
            if model.pairing || model.status.resumingPairing { pairingCard }
        }
        .alert(confirmation?.choice.title ?? "", isPresented: Binding(
            get: { confirmation != nil }, set: { if !$0 { confirmation = nil } }
        ), presenting: confirmation) { review in
            Button(review.choice.confirm, role: review.edits == 0 ? nil : .destructive) {
                model.run { try $0.confirmReset(review) }
            }
            Button(review.choice.cancel, role: .cancel) {}
        } message: { review in
            if let body = review.choice.body { Text(verbatim: body) }
        }
        .background { SettingsMarker(id: "sync-settings") }
        .background { WindowAnchor(model: model).allowsHitTesting(false) }
        .onAppear { model.attach() }
        .onDisappear {
            model.detach()
            if recoveryList != nil { clearRecovery() }
            pairingCode = ""
            words = ""
        }
        .onChange(of: model.rootMode) { words = "" }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.willCloseNotification)) {
            if let window = model.windowAnchor?.window, $0.object as? NSWindow === window {
                words = ""
                model.closePhraseReveal()
            }
        }
        .onChange(of: model.preview != nil) {
            if model.preview != nil && model.status.recoverySelection != nil { clearRecovery() }
        }
        .sheet(item: $modal, content: confirmationSheet)
        .modifier(PhraseSheet(model: model, enabled: !repairing))
    }

    private var statusCard: some View {
        card("Connection", disableWhenBusy: false) {
            SyncConnectionStatus(status: model.status,
                                 reviewedEdits: model.status.restoredWriter == nil ? nil : model.replacement?.reset?.edits)
            if let reason = model.status.dailyLimitMessage {
                Text(verbatim: reason).textSelection(.enabled)
            }
            if let retry = model.status.retryMessage {
                Text(verbatim: retry)
            }
            if model.busy { ProgressView().controlSize(.small).accessibilityLabel("Working") }
            if let error = model.error, error != model.status.error, model.status.rotationLimit == nil {
                let message = model.operationMessage(error)
                Text(message).foregroundStyle(.primary).textSelection(.enabled)
                    .background { SettingsMarker(id: "sync-error", text: message) }
            }
            if Self.earlierRecovery(model.error ?? model.status.error) != nil {
                Button("Join with a recovery phrase") {
                    if model.status.resumingPairing || model.pairing { confirmPairingExit = true }
                    else { model.reviewLater(restartWithPhrase: true) }
                }.disabled(model.busy).confirmationDialog("Cancel Pairing?", isPresented: $confirmPairingExit) {
                    Button("Cancel Pairing", role: .destructive) { model.reviewLater(restartWithPhrase: true) }
                }
            }
            if model.status.canRetry && !model.status.rotating && !model.status.recovery.blocksSync && model.status.restoredWriter == nil {
                Button("Retry") { model.run { $0.retry() } }.disabled(model.busy || model.status.receiving)
            }
            if let notice = Self.invitationMessage(model.status) {
                Text(verbatim: notice).foregroundStyle(.red).textSelection(.enabled)
                    .background { SettingsMarker(id: "sync-invitation-notice", text: notice) }
            }
        }
    }

    nonisolated static let newGroupConfirmation = "If you have another Mac in the group or your recovery phrase, use that first. Try Review Replacement… or Match Sync Group… first if available. You can’t go back to the old group. Everything in this Mac’s workspace, including unsent edits, will start the new group. Pair each other Mac again."

    private var setupCard: some View {
        card("Set up sync", marker: "sync-setup") {
            if model.rootMode == nil {
                if !model.status.canRejoin {
                    deploymentFields
                    let create = "Create a sync group"
                    Button(create) {
                        withDeployment { model.beginCreation(.create, deployment: $0) }
                    }
                    .background { SettingsMarker(id: "sync-create", text: create) }
                    .id("sync-create")
                }
                Button("Pair with another Mac") { model.rootMode = .pairing }
                    .background { SettingsMarker(id: "sync-join", text: "Pair with another Mac") }
                    .id("sync-join")
                Button("Join with a recovery phrase") { clearRecovery(); model.rootMode = .recovery }
                    .background { SettingsMarker(id: "sync-phrase", text: "Join with a recovery phrase") }
                Text("Use this if you can’t pair with a Mac that’s already in the group.")
                if model.status.canRejoin && model.status.issue == .removed {
                    Text("Use the group’s current recovery phrase. It changed when this Mac was removed.")
                }
                if let notice = model.status.earlierEntryNotice {
                    Text(verbatim: notice).background { SettingsMarker(id: "sync-earlier-entry", text: notice) }
                }
            }
            if let mode = model.rootMode {
                if model.pairing {
                    let waiting = model.pairApproval == nil
                        ? "Waiting for your other Mac to finish pairing." : "Click Approve Pairing to continue."
                    Text(waiting).background { SettingsMarker(id: "sync-setup-waiting", text: waiting) }
                } else {
                    if mode == .create || mode == .restart { createControls }
                    if mode == .pairing { joinControls }
                    Button("Back") {
                        pairingCode = ""
                        pairingLink = ""
                        model.provision = nil
                        model.error = nil
                        model.rootMode = nil
                    }
                }
            }
        }
    }

    @ViewBuilder private var joinControls: some View {
        let link = pairingLink
        let invitation = try? parseSyncPairingLink(link: link)
        SettingsInput(label: "Paste pairing link", text: $pairingLink)
            .onChange(of: pairingLink) { pairingCode = "" }
        if let invitation {
            if invitation.deployment != setupServer {
                Text("This link uses a different sync server. Continue only if your own other Mac shows the same address and key. Pairing shares this Mac’s tabs with the Mac that sent the link.")
                    .foregroundStyle(.red).fixedSize(horizontal: false, vertical: true)
            } else {
                Text("Check that your other Mac shows this server.")
            }
            serverLine(invitation.deployment)
        } else if !link.isEmpty {
            Text("Ararat can’t read this link. Copy the whole link again. If that doesn’t help, update Ararat on both Macs.")
        }
        SettingsInput(label: "8-digit code", text: $pairingCode, secure: true)
        Button("Start pairing") {
            let code = Self.pastedCode(pairingCode)
            pairingCode = ""
            model.run({ try $0.joinPair(link: link, code: code) }) { model.pairing = true }
        }
        .disabled(invitation == nil || Self.pastedCode(pairingCode).utf8.count != 8)
    }

    private func copy(_ value: String) {
        NSPasteboard.general.clearContents()
        if !NSPasteboard.general.setString(value, forType: .string) {
            model.error = "Couldn’t copy. Select the text and copy it again."
        } else {
            copied = value
        }
    }

    @ViewBuilder private var createControls: some View {
        let restart = model.rootMode == .restart
        if restart && !model.localRows.isEmpty {
            Text("These items will stay on this Mac when you start the new group.").fontWeight(.medium)
            LocalSyncList(rows: model.localRows)
        }
        if restart && model.provision == nil {
            Text("Enter the new deployment generation from your sync server operator.")
            deploymentFields
        }
        ForEach(model.oversized, id: \.key) { record in
            if model.rootMode == .restart {
                OversizedNotice(record: record, keep: nil)
            } else if model.choices.keepLocal.contains(record.key) {
                Button("Include \(record.name) Again") { model.choices.keepLocal.remove(record.key) }
            } else {
                OversizedNotice(record: record) { model.choices.exclude(record) }
            }
        }
        if let (provision, server) = model.provision {
            serverLine(server)
            if restart { Text("Pasting the signed proof starts the new group with this Mac’s workspace. Items you kept on this Mac stay on this Mac.") }
            Text("Run this command on the operator’s Mac. Check that the numbers match before typing y.")
            HStack {
                ScrollView(.horizontal) {
                    Text(verbatim: provision.command).font(.system(.caption, design: .monospaced)).textSelection(.enabled)
                }
                Button(copied == provision.command ? "Copied" : "Copy") { copy(provision.command) }
            }
            Text("Check number: \(provision.number)").monospacedDigit()
            Text("If Terminal can’t find sync-operator, install it with the steps in docs/sync-operator.md in the Ararat repository.").font(.caption).foregroundStyle(.secondary)
            Text("Paste the proof from sync-operator.")
            Button("Paste") {
                guard let proof = NSPasteboard.general.string(forType: .string), proof.utf8.count <= 5464 else {
                    model.error = "Copy the proof from sync-operator and paste it again."
                    return
                }
                if restart {
                    model.run { try $0.startNewGroup(proof: proof) }
                } else {
                    let choices = model.choices
                    model.run({ try $0.importProof(proof, choices: choices.json()) }) { model.preview = $0 }
                }
            }
        } else {
            if !model.oversized.isEmpty {
                if restart { Button("Check Again") { model.beginCreation(.restart) } }
                Button("Review Later") { model.rootMode = nil }
            }
            Button(restart ? "Request Approval" : "Create a sync group") { withDeployment(model.createRequest) }
                .disabled(!model.canRequestApproval || restart && generation.isEmpty)
        }
    }

    nonisolated static func pastedCode(_ value: String) -> String {
        value.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func previewCard(_ preview: SyncInitialPreview) -> some View {
        SyncReviewCard(preview: preview, notice: model.reviewNotice, choices: model.choices, update: model.refreshPreview, later: {
            model.reviewLater()
            clearRecovery()
        }, approve: {
            if let removal = model.status.removal {
                modal = .join(removal, preview)
            } else { model.approvePreview() }
        })
        .disabled(model.busy || model.status.receiving)
    }

    private var deviceCard: some View {
        card("Devices", disableWhenBusy: false) {
            if let notice = model.status.movedNotice { Text(verbatim: notice) }
            if let notice = model.status.phraseNotice {
                Text(verbatim: notice).background { SettingsMarker(id: "sync-phrase-notice") }
            }
            if case .unseen = model.status.rotation, let message = model.status.operationMessage {
                Text(verbatim: message)
            }
            ForEach(model.status.devices, id: \.id) { device in
                HStack {
                    deviceLabel(device)
                    Spacer()
                    if device.own { Text("This Mac").foregroundStyle(.secondary) }
                    else {
                        Button("Remove…") { reviewRotation([device.id]) }
                            .disabled(!canRotate)
                    }
                }
            }
            HStack {
                Button("Pair a Mac") {
                    model.run({ try $0.invite() }) { model.invite = $0; model.pairing = true }
                }
                .disabled(!model.status.membershipAvailable)
                Button("Show Recovery Phrase", action: model.revealPhrase)
            }
            .disabled(model.busy || model.status.receiving)
            PhraseRevealStatus(model: model)
            Button("Change Recovery Phrase…") { reviewRotation([]) }.disabled(!canRotate)
        }
        .onDisappear {
            if model.phrase == nil { model.closePhraseReveal() }
        }
    }

    private var canRotate: Bool {
        !model.busy && model.status.membershipAvailable && model.status.rotation == .idle && !model.status.receiving && !model.pairing
    }

    private var pairingCard: some View {
        card("Pair a Mac") {
            if let invite = model.invite {
                if let qr = qrCode(invite.link) {
                    Image(nsImage: qr).interpolation(.none).resizable().frame(width: 132, height: 132)
                        .accessibilityLabel("Pairing link QR code")
                }
                Text(verbatim: invite.link).textSelection(.enabled)
                Button(copied == invite.link ? "Copied" : "Copy Link") { copy(invite.link) }
                Text(invite.code).font(.system(.title3, design: .monospaced))
                if let server = try? parseSyncPairingLink(link: invite.link).deployment {
                    Text("Check that your other Mac shows this server.")
                    serverLine(server)
                }
                Text("Expires at \(invite.expires.formatted(date: .omitted, time: .shortened)).")
                Text("If the link isn’t recognized, update Ararat on both Macs and create a new invitation.")
            }
            if let identity = model.pairApproval {
                Text("Verify that both Macs show this device ID before approving.")
                Text(identity).font(.system(.caption, design: .monospaced)).textSelection(.enabled)
                if !model.busy, let notice = model.status.approvalNotice { Text(notice) }
                Button("Approve Pairing", action: model.approvePairing)
                    .disabled(model.status.receiving).accessibilityIdentifier("sync-approve-pairing")
            } else if let message = model.status.pairingWaitMessage {
                Text(message)
            }
            Button("Cancel Pairing") {
                model.run({ try $0.cancelPairing() }) { model.closePairing() }
            }
            .background { SettingsMarker(id: "sync-cancel-pairing") }
        }
        .background { SettingsMarker(id: "sync-pairing-card") }
    }

    private func deviceLabel(_ device: SyncDeviceStatus) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: model.status.deviceList.name(device.id))
            let date = model.status.firstVerified[device.id]?.formatted(date: .abbreviated, time: .omitted)
            Text("Revision \(device.revision)" + (date.map { " · First verified " + $0 } ?? ""))
                .font(.caption).foregroundStyle(.secondary)
            if device.joinedWithPhrase { Text("Joined with recovery phrase").font(.caption) }
        }
    }

    private func card<Content: View>(_ heading: String, marker: String? = nil, disableWhenBusy: Bool = true,
                                     @ViewBuilder content: () -> Content) -> some View {
        SettingsGroupCard(heading: heading, marker: marker) {
            VStack(alignment: .leading, spacing: 10, content: content)
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .disabled(model.busy && disableWhenBusy)
        }
    }

    private var setupServer: SyncDeployment {
        if model.status.canRejoin, let saved = model.status.deployment { return saved }
        return Self.defaultServer
    }

    private func withDeployment(_ action: (SyncDeployment) -> Void) {
        guard customServer || model.rootMode == .restart else { return action(setupServer) }
        guard let generation = WorkspaceSync.decodeBase64url(generation, count: 16),
              let key = WorkspaceSync.decodeBase64url(operatorKey, count: 32) else {
            model.error = "Enter a 22-character generation and a 43-character operator public key in unpadded base64url."
            return
        }
        action(SyncDeployment(origin: origin, generation: generation, operator: key))
    }

    private func deploymentField(_ title: String, text: Binding<String>) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.callout).background { SettingsMarker(id: "sync-field-\(title)", text: title) }
            SettingsInput(label: title, text: text).labelsHidden()
        }
    }

    @ViewBuilder private var deploymentFields: some View {
        if customServer || model.rootMode == .restart {
            deploymentField("Sync server origin", text: $origin)
            deploymentField("Deployment generation", text: $generation)
            deploymentField("Operator public key", text: $operatorKey)
            if model.rootMode != .restart { Button("Use original server") { customServer = false } }
        } else {
            if setupServer == Self.defaultServer {
                Text("The Ararat sync server is private. Its operator must approve new groups.")
            } else {
                serverLine(setupServer)
            }
            Button("Use another sync server…") {
                origin = setupServer.origin
                generation = WorkspaceSync.base64url(setupServer.generation)
                operatorKey = WorkspaceSync.base64url(setupServer.operator)
                customServer = true
            }
        }
    }

    private func serverLine(_ server: SyncDeployment) -> some View {
        let label = server == Self.defaultServer ? "Ararat sync server"
            : "\(server.origin)\n\(WorkspaceSync.base64url(server.operator))"
        return Text(verbatim: label).font(.caption.monospaced()).textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
    }


    @ViewBuilder private var operations: some View {
        let status = model.status
        if status.recovery.blocksSync {
            card("Set up sync") {
                if let message = status.operationMessage { Text(verbatim: message) }
                switch status.recoveryAction {
                case .reviewDevices:
                    Button("Review Devices") { clearRecovery(); model.rootMode = .recovery }
                case .reviewMerge:
                    Button("Review Workspace Merge") { model.run { try $0.resumePreview() } }
                case .resume, .retry:
                    Button(status.recoveryAction == .resume ? "Resume Recovery" : "Try Again…") {
                        model.run { try $0.resumeRecovery() }
                    }
                case nil: EmptyView()
                }
                if status.offerNewPhrase {
                    Text("If the recovery phrase was changed on another Mac, enter the new one.")
                    Button("Enter New Phrase…") {
                        clearRecovery()
                        model.rootMode = .newPhrase
                    }
                }
                if status.canCancelRecovery {
                    Button("Cancel Recovery", action: model.cancelRecovery)
                }
            }
        } else if let damage = status.damage {
            card("Restore sync on this Mac") {
                Text(verbatim: damage.message)
                Button("Repair Sync…") { modal = .repair(damage) }
                    .background { SettingsMarker(id: "sync-repair", text: damage.message) }
            }
        } else if let writer = status.restoredWriter {
            card("Restore sync on this Mac") {
                if let message = status.operationMessage { Text(verbatim: message) }
                if status.replacing {
                    Button("Resume Replacement") { model.run { try $0.resumeReplacement() } }
                } else if let replacement = model.replacement, replacement.reset != nil {
                    Text(verbatim: replacement.detail)
                    Button("Match Sync Group…") { modal = .replacement(replacement, writer.pinsSurvived) }
                } else {
                    Button("Review Replacement…") {
                        model.run({ try $0.reviewReplacement() }) { review in
                            if review.reset == nil { modal = .replacement(review, writer.pinsSurvived) }
                            else { model.replacement = review }
                        }
                    }
                    .background { SettingsMarker(id: "sync-review-replacement") }
                }
            }
        } else if status.rotating || status.rotation == .review {
            card("Devices") {
            if let notice = model.status.movedNotice { Text(verbatim: notice) }
                if let message = status.operationMessage { Text(verbatim: message) }
                if status.rotation == .review {
                    if let lost = status.rotationLost {
                        Button("Review Devices") { reviewRotation(lost) }
                        Button("Cancel") { model.run { $0.dismissRotationReview() } }
                    } else {
                        Button("Back to Devices") { model.run { $0.dismissRotationReview() } }
                    }
                } else {
                    if !status.advancingRotation {
                        Button(status.rotationLimit == nil ? "Resume" : "Try Again…") { model.run { try $0.runRotation() } }
                    }
                    if status.canCancelRotation {
                        Button("Cancel") { model.run { _ = try $0.advanceRotation(cancel: true) } }
                    }
                }
            }
        }
    }

    private func reviewRotation(_ lost: [Data]) {
        model.run({ try $0.reviewRotation(lost: lost) }) { review in
            keep = []
            finalList = false
            modal = .rotation(review)
        }
    }

    private var repairing: Bool {
        if case .repair = modal { true } else { false }
    }

    private enum Confirmation: Identifiable {
        case rotation(SyncReplicaRotationReview)
        case join(WorkspaceSyncStatus.Removal, SyncInitialPreview)
        case replacement(WorkspaceSync.Replacement, Bool)
        case repair(SyncLocalDamage)
        var id: Int {
            switch self { case .rotation: 0; case .join: 1; case .replacement: 2; case .repair: 3 }
        }
    }

    @ViewBuilder private func confirmationSheet(_ item: Confirmation) -> some View {
        switch item {
        case .rotation(let review):
            let removal = SyncRemoval(devices: model.status.deviceList, lost: review.lost, candidates: review.candidates)
            let name = review.lost.first.map(removal.devices.name)
            let title = name.map { "Remove “\($0)” from the sync group?" } ?? "Change the recovery phrase?"
            let choosing = !removal.related.isEmpty && !finalList
            let deletes = !removal.removing(keep).isEmpty
            let submit = !deletes ? "Change Recovery Phrase" : finalList ? "Remove Devices and Change Phrase" : "Remove"
            SyncDeviceConfirmation(title: title, action: choosing ? "Continue" : submit,
                                   destructive: deletes && !choosing, confirm: {
                if choosing { finalList = true; return }
                let kept = Array(keep)
                modal = nil
                model.run { sync in
                    try sync.confirmRotation(review, keep: kept)
                    try sync.runRotation()
                }
            }, cancel: { modal = nil }) {
                if let name {
                    Text("“\(name)” will stop syncing with the group, but keeps the spaces and tabs already on it. Your recovery phrase will change.")
                } else {
                    Text("Your current phrase will stop working. Save the new phrase when the change is complete.")
                }
                if choosing {
                    Text(verbatim: removal.explanation)
                    SyncDeviceChoices(devices: removal.devices, ids: removal.related, keeping: true, selected: $keep)
                } else if finalList {
                    SyncRemovalSummary(removal: removal, keep: keep)
                }
            }
        case .join(let removal, let preview):
            SyncDeviceConfirmation(title: "Remove these devices and join the sync group?", action: "Remove Devices and Join",
                                   destructive: true, confirm: {
                modal = nil
                if model.preview == preview { model.approvePreview(removal: removal) }
            }, cancel: { modal = nil }) {
                Text("The devices listed below will stop syncing. Save the new recovery phrase when recovery finishes.")
                SyncRemovalSummary(removal)
            }
        case .repair(let damage):
            SyncRepairConfirmation(model: model, damage: damage) { modal = nil }
        case .replacement(let review, let pins):
            SyncDeviceConfirmation(title: review.title, action: review.discards ? "Discard and Match" : review.reset == nil ? "Replace" : "Match",
                                   destructive: review.discards, confirm: {
                modal = nil
                model.replacement = nil
                model.run { try $0.confirmReplacement(review) }
            }, cancel: { modal = nil; model.replacement = nil }) {
                if review.reset != nil {
                    Text("This Mac will show the group’s current spaces and tabs, and will replace its earlier entry in Devices.")
                    if let warning = review.discardWarning { Text(verbatim: warning) }
                } else { Text(verbatim: review.detail) }
                Text("Previous device ID: \(SyncDeviceList.hex(review.oldDevice))")
                Text("New device ID: \(SyncDeviceList.hex(review.newDevice))")
                if review.reset?.pinPresent ?? pins {
                    Text("This Mac’s own record of its last sync is available.")
                } else {
                    Text("This Mac’s own record of its last sync is missing, so Ararat can’t tell whether the sync server is hiding newer changes.")
                }
            }
        }
    }

    private var recoverySetup: some View {
        card("Set up sync") {
            if let devices = recoveryList {
                Text("If the sync server shows an older device list and matching data, this Mac can’t tell whether newer changes are missing. If another Mac is still in the group, pair with it instead.")
                if let selection = relatedReview {
                    Text(verbatim: selection.explanation)
                    SyncDeviceChoices(devices: devices, ids: selection.related, keeping: true, selected: $keep)
                    Button("Review Workspace Merge") {
                        let kept = Array(keep)
                        model.run { try $0.reviewRecoveryMerge(keep: kept) }
                    }
                } else {
                    Text("Which Macs did you lose?").bold()
                    let full = devices.ids.count >= 8
                    Text(full ? Self.fullRecovery : "Select the Macs you lost. If you still have them all, leave the list unchecked.")
                    SyncDeviceChoices(devices: devices, ids: devices.ids, keeping: false, selected: $lost)
                    if !lost.isEmpty {
                        Text("The selected Macs will be removed from the sync group. Your recovery phrase will change.")
                    }
                    Button("Review Workspace Merge") {
                        let selected = devices.ids.filter(lost.contains)
                        model.run({ sync in
                            let review = try sync.reviewRecovery(lost: selected)
                            let removal = SyncRemoval(devices: devices, lost: selected, candidates: review.removals)
                            if removal.related.isEmpty { try sync.reviewRecoveryMerge(keep: []) }
                            return removal
                        }) { if !$0.related.isEmpty { relatedReview = $0 } }
                    }.disabled(full && devices.ids.allSatisfy { !lost.contains($0) })
                }
            } else {
                deploymentFields
                SettingsInput(label: "24-word recovery phrase", text: $words, secure: true)
                if model.busy { Text("Checking the sync group…") }
                Button("Continue") {
                    withDeployment { deployment in
                        let input = words
                        model.run({ try $0.beginRecovery(phrase: input, deployment: deployment) }) {
                            words = ""
                            recoveryList = SyncDeviceList($0.devices.map(\.id))
                        }
                    }
                }
                .disabled(words.isEmpty).keyboardShortcut(.defaultAction)
            }
            Button("Cancel", role: .cancel) {
                if recoveryList != nil { model.reviewLater() }
                clearRecovery()
            }.keyboardShortcut(.cancelAction)
        }
    }

    private func clearRecovery() {
        words = ""
        recoveryList = nil
        lost = []
        relatedReview = nil
        keep = []
        model.rootMode = nil
    }
    nonisolated static let fullRecovery = "This group already has 8 Macs. Select a Mac you no longer use, then continue."
    nonisolated static let fullInvitation = "This group already has 8 Macs. Remove one under Devices, then create a new invitation."

    nonisolated static func invitationMessage(_ status: WorkspaceSyncStatus) -> String? {
        guard let reason = status.invitationFailure else { return status.invitationNotice }
        switch reason {
        case "Sync group is full": return fullInvitation
        case "Pairing authentication failed", "Invalid invitation or eight-digit code":
            return "Pairing failed. Update Ararat on both Macs, create a new invitation, and enter its code on the other Mac."
        default:
            guard let detail = WorkspaceSyncStatus.knownStatusMessage(reason) else { return "Pairing failed. Create a new invitation and try again." }
            return reason == status.error ? "Pairing failed. Try again once this Mac can sync." : "Pairing failed. " + detail
        }
    }

    nonisolated static func earlierRecovery(_ error: String?) -> String? {
        let prefix = "Earlier recovery joined "
        guard let error, error.hasPrefix(prefix),
              let id = WorkspaceSync.decodeBase64url(String(error.dropFirst(prefix.count)), count: 32) else { return nil }
        return "An earlier recovery added this Mac to the group, but it can’t be finished here. Your edits stay on this Mac. On another Mac, remove the earlier entry (\(SyncDeviceList.shortID(id))) under Devices, then pair this Mac again. If you don’t have another Mac, join with your recovery phrase and select the earlier entry as lost."
    }

    nonisolated static func statusMessage(_ error: String, pairing: Bool = false, groupChange: Bool = false, rotating: Bool = false, automatic: Bool = false) -> String {
        if error == "The relay already hosts a different genesis." {
            return "This sync server already has a group for this generation. Its operator must set up a new deployment generation."
        }
        if error == "Pairing failed." { return "Pairing failed. Create a new invitation and try again." }
        if error == "Sync group is full" { return fullInvitation }
        if error == "Recovery needs a free slot or an explicit removal" { return fullRecovery }
        if let notice = earlierRecovery(error) { return notice }
        if let issue = SyncIssue(error) { return issue.message(pairing: pairing, automatic: automatic) }
        if pairing && error == "Unexpected CBOR tuple length" {
            return SyncIssue.pairing.message(pairing: true)
        }
        if error == "Finish the pending recovery first" || groupChange && (error == "Relay returned HTTP 409" || error == "Sync server returned HTTP 409") {
            return SyncRotationLimit(retryAfter: nil).groupBusyMessage
        }
        return WorkspaceSyncStatus.knownStatusMessage(error, rotating: rotating) ?? error.replacingOccurrences(of: "Relay", with: "Sync server").replacingOccurrences(of: "relay", with: "sync server")
    }

    private func qrCode(_ value: String) -> NSImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(value.utf8)
        guard let output = filter.outputImage,
              let image = CIContext().createCGImage(output, from: output.extent) else { return nil }
        return NSImage(cgImage: image, size: output.extent.size)
    }
}

@MainActor package func checkPairingCard(_ sync: WorkspaceSync) throws {
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 1000),
                          styleMask: .borderless, backing: .buffered, defer: false)
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    window.contentView = host
    window.orderFront(nil)
    defer { window.orderOut(nil) }
    func visible(_ view: NSView, id: String) -> Bool {
        if let marker = view as? SettingsMarkerView, marker.identifier?.rawValue == id {
            return marker.isEnabled && !marker.visibleRect.isEmpty && !marker.isHiddenOrHasHiddenAncestor
        }
        return view.subviews.contains { visible($0, id: id) }
    }
    let limit = Date().addingTimeInterval(5)
    while !visible(host, id: "sync-pairing-card") || !visible(host, id: "sync-cancel-pairing") {
        guard Date() < limit else { throw CoreError.Store(message: "Missing Cancel Pairing button.") }
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.1))
    }
}
