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

    var profiles: [String: String] = [:]
    var directories: [String: String] = [:]
    var inputs: [String: String] = [:]
    var answers: [Answer] = []
    var values: [Resolution] = []
    var keepLocal: Set<SyncRecordKey> = []

    enum CodingKeys: String, CodingKey {
        case profiles, directories, values, inputs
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

    mutating func pair(shared: String, local: String?) {
        profiles = profiles.filter { $0.value != shared }
        directories[shared] = nil
        if let local { profiles[local] = shared }
        else { directories[shared] = SyncProfileDirectory.newName() }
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
final class SyncSettingsModel: ObservableObject {
    @Published var status = WorkspaceSyncStatus()
    @Published private var running = false
    var busy: Bool { running || status.restoreBusy }
    @Published var error: String?
    @Published var preview: SyncInitialPreview? {
        didSet { if preview == nil { reviewNotice = nil } }
    }
    private(set) var reviewNotice: String?
    private static let changedReview = "This Mac or the sync group changed during your review. Check the updated merge before you approve it."
    var announceReview: (String) -> Void = { message in
        NSAccessibility.post(element: NSApplication.shared, notification: .announcementRequested,
                             userInfo: [.announcement: message, .priority: NSAccessibilityPriorityLevel.medium.rawValue])
    }
    @Published var choices = SyncSettingsChoices()
    @Published var oversized: [OversizedRecord] = []
    @Published var provision: Data?
    @Published var invite: WorkspaceSyncInvite?
    @Published var pairApproval: String?
    @Published var pairing = false
    @Published var phrase: String?
    @Published var rootMode: RootMode?

    enum RootMode: Hashable { case create, pairing }
    private var auth: LAContext?
    private var authID: UUID?
    private let observerID = UUID()
    let sync: WorkspaceSync

    init(sync: WorkspaceSync) { self.sync = sync }

    func attach() {
        sync.observe(id: observerID) { [weak self] event in
            guard let self else { return }
            switch event {
            case .status(let status):
                if status.canSetUp { self.preview = nil }
                self.status = status
            case .preview(let preview, let answers, let changed):
                do {
                    self.choices = try SyncSettingsChoices.restored(preview, answers: answers)
                    if changed, self.reviewNotice == nil {
                        let choices = self.choices
                        let kept = !choices.profiles.isEmpty || !choices.directories.isEmpty ||
                            !choices.values.isEmpty || !choices.keepLocal.isEmpty
                        let notice = Self.changedReview + (kept ? " Answers that still apply were kept." : "")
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
            case .phraseCreated: revealPhrase()
            }
        }
    }

    func detach() {
        auth?.invalidate()
        auth = nil
        authID = nil
        phrase = nil
        sync.observe(id: observerID, nil)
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
            case .failure(let error): self.error = (error as? CoreError)?.storeMessage ?? error.localizedDescription
            }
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
        let context = LAContext()
        let id = UUID()
        authID = id
        auth = context
        context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: "Show the sync recovery phrase") { [weak self] valid, _ in
            DispatchQueue.main.async {
                guard let self, self.authID == id else { return }
                self.auth = nil
                if valid {
                    self.run({ try $0.showPhrase() }) {
                        if self.authID == id { self.phrase = $0 }
                        self.authID = nil
                    }
                }
                else { self.error = "Device authentication failed." }
            }
        }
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

    func reviewLater() {
        run({ $0.closePreview() }) {
            self.preview = nil
            self.choices = SyncSettingsChoices()
        }
    }

    func approvePreview() {
        guard let preview else { return }
        let choices = choices
        run({ try $0.approvePreview(preview, choices: choices.json()) }) { self.preview = nil }
    }
}

struct SyncConnectionStatus: View {
    let status: WorkspaceSyncStatus

    var body: some View {
        Label(status.connectionStatus, systemImage: status.active ? "arrow.triangle.2.circlepath" : "pause.circle")
            .font(.headline)
            .textSelection(.enabled)
        if let message = status.historyMessage(at: Date()) {
            Text(message).textSelection(.enabled)
        }
        if status.checkingHistory, let detail = status.historyDetail {
            Text(detail).textSelection(.enabled)
        }
        if status.waitingForMac && status.error == nil && status.connectionStatus == "Waiting to send" {
            Text(WorkspaceSyncStatus.otherMac).textSelection(.enabled)
        }
        if let pending = status.pending {
            let held = pending.blocked + pending.oversized + pending.dependent
            if pending.queued > 0 {
                Text(status.waitingEdits(pending.queued))
            }
            if pending.sealed > 0 {
                Text(pending.sealed == 1 ? "1 edit waiting for confirmation" : "\(pending.sealed) edits waiting for confirmation")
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
        if let error = status.error, !status.checkingHistory {
            let waiting = status.connectionStatus == "Waiting to send" ||
                status.active && (error == "Relay request failed" || error == "Relay returned HTTP 429")
            let reason = switch status.failureKind {
            case .relayBusy where status.retriesAutomatically:
                "The sync server is busy. Ararat will retry automatically."
            case _ where status.retriesAutomatically && error == "Relay request failed":
                "Can’t reach the sync server. Ararat will retry automatically."
            default: SyncSettingsPane.statusMessage(error, pairing: status.resumingPairing)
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
    var message: String {
        switch reason {
        case .remoteDeletion: "“\(title)” was deleted on another Mac before your restore was sent."
        case .retryDeadline: "“\(title)” couldn’t be restored. Ararat stopped trying to send restores from this Mac after 23 days."
        }
    }

    func selectableURL(canOpen: Bool) -> String? {
        guard let url, !url.isEmpty, title != url, !canOpen || openableURL == nil else { return nil }
        return url
    }

    var openableURL: String? {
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

    var choice: Choice? {
        guard reason != .membershipChanged else { return nil }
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

struct SyncSettingsPane: View {


    @StateObject private var model: SyncSettingsModel
    @State private var origin = "https://ararat-sync.iodine2.net"
    @State private var generation = ""
    @State private var operatorKey = ""
    @State private var pairingLink = ""
    @State private var pairingCode = ""
    @State private var phraseStored = false
    @State private var confirmation: SyncResetReview?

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
                    if let choice = review.choice {
                        Text(verbatim: choice.detail)
                        Button(choice.button) { confirmation = review }
                    }
                    if let error = model.error { Text(verbatim: error) }
                }
            } else if model.status.pausedForDeviceChange {
                card("Connection") {
                    Text("Sync is paused. This Mac needs to catch up after a device change. Your edits are kept on this Mac.")
                }
            } else {
                statusCard
            }
            if let matched = model.status.matched {
                card("Sync") {
                    Text(verbatim: matched)
                    Button("OK") { model.run { try $0.dismissMatch() } }
                        .accessibilityHint(Text(verbatim: matched))
                }
            }
            if model.status.restoreReadFailed {
                if let message = model.status.restoreReadMessage {
                    Text(verbatim: message).textSelection(.enabled)
                }
            } else if let notice = model.status.restoreNotice {
                card("Restore not completed") {
                    if notice.count > 1 { Text("1 of \(notice.count)") }
                    Text(verbatim: notice.message).textSelection(.enabled)
                    if let url = notice.selectableURL(canOpen: openTab != nil) {
                        Text(verbatim: url).textSelection(.enabled)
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
                                .accessibilityHint("Dismisses all restore notices.")
                        }
                    }
                }
            }
            if model.status.resumingPairing && !model.status.setupAvailable {}
            else if let preview = model.preview { previewCard(preview) }
            else if model.status.setupAvailable && (!model.status.publishing || model.status.reviewingPublication) {
                card("First sync") {
                    Button("Review Workspace Merge") { model.run({ try $0.resumePreview() }) }
                        .disabled(model.status.receiving || model.status.resumingPairing && model.status.retryAt != nil)
                }
            }
            else if model.status.active {
                deviceCard
                if let deployment = model.status.deployment {
                    card("Deployment details", disableWhenBusy: false) {
                        LabeledContent("Sync server origin", value: deployment.origin)
                        LabeledContent("Deployment generation", value: WorkspaceSync.base64url(deployment.generation))
                        LabeledContent("Operator public key", value: WorkspaceSync.base64url(deployment.operator))
                    }.textSelection(.enabled)
                }
            }
            else if model.status.canSetUp && !model.status.receiving {
                if model.status.updateNotice {
                    card("Sync was turned off by this update.") {
                        Text("This version of Ararat uses a new sync format. Your tabs, spaces and Archive on this Mac are unchanged.")
                        Text("To keep your Macs in sync, update Ararat on each Mac, then set up sync again.")
                        Button("OK") { model.run { try $0.dismissUpdateNotice() } }
                    }
                }
                setupCard
            }
            if model.pairing || model.status.resumingPairing { pairingCard }
        }
        .alert(confirmation?.choice?.title ?? "", isPresented: Binding(
            get: { confirmation != nil }, set: { if !$0 { confirmation = nil } }
        ), presenting: confirmation) { review in
            if let choice = review.choice {
                Button(choice.confirm, role: review.edits == 0 ? nil : .destructive) {
                    model.run { try $0.confirmReset(review) }
                }
                Button(choice.cancel, role: .cancel) {}
            }
        } message: { review in
            if let body = review.choice?.body { Text(verbatim: body) }
        }
        .background { SettingsMarker(id: "sync-settings") }
        .onAppear { model.attach() }
        .onDisappear {
            model.detach()
            pairingCode = ""
        }
        .sheet(isPresented: Binding(get: { model.phrase != nil }, set: { if !$0 { model.phrase = nil } })) {
            VStack(alignment: .leading, spacing: 16) {
                Text("Recovery phrase").font(.title2)
                Text("Store these 24 words somewhere you can access if you lose every synced Mac.")
                if let phrase = model.phrase {
                    Text(phrase).font(.system(.body, design: .monospaced)).textSelection(.disabled)
                        .accessibilityIdentifier("sync-recovery-words")
                }
                Toggle("I saved all 24 words in order", isOn: $phraseStored)
                Button("Done") { model.phrase = nil }.disabled(!phraseStored).keyboardShortcut(.defaultAction)
            }
            .padding(24).frame(width: 480)
            .onDisappear { phraseStored = false }
        }
    }

    private var statusCard: some View {
        card("Connection", disableWhenBusy: false) {
            SyncConnectionStatus(status: model.status)
            if let reason = model.status.dailyLimitMessage {
                Text(verbatim: reason).textSelection(.enabled)
            }
            if let retry = model.status.retryMessage {
                Text(verbatim: retry)
            }
            if model.busy { ProgressView().controlSize(.small).accessibilityLabel("Working") }
            if let error = model.error, error != model.status.error {
                Text(Self.statusMessage(error, pairing: model.status.resumingPairing || model.pairing)).foregroundStyle(.primary).textSelection(.enabled)
                    .background { SettingsMarker(id: "sync-error", text: Self.statusMessage(error, pairing: model.status.resumingPairing || model.pairing)) }
            }
            if model.status.canRetry {
                Button("Retry") { model.run { $0.retry() } }.disabled(model.busy || model.status.receiving)
            }
            if let notice = Self.invitationMessage(model.status) {
                Text(verbatim: notice).foregroundStyle(.red).textSelection(.enabled)
                    .background { SettingsMarker(id: "sync-invitation-notice", text: notice) }
            }
        }
    }

    private var setupCard: some View {
        card("Set up sync", marker: "sync-setup") {
            if model.rootMode == nil {
                let create = "Create a sync group"
                Button(create) {
                    model.rootMode = .create
                    model.choices = SyncSettingsChoices()
                    model.run({ try JSONDecoder().decode([OversizedRecord].self, from: Data($0.preflight().utf8)) }) {
                        model.oversized = $0
                    }
                }
                .background { SettingsMarker(id: "sync-create", text: create) }
                .id("sync-create")
                Button("Pair with another Mac") { model.rootMode = .pairing }
                    .id("sync-join")
            }
            if let mode = model.rootMode {
                if !model.pairing {
                    deploymentFields
                    if mode == .create { createControls }
                    if mode == .pairing {
                        TextField("Pairing link or rendezvous ID", text: $pairingLink)
                        SecureField("Pairing code", text: $pairingCode)
                        Button("Start pairing") {
                            withDeployment { deployment in
                                let link = pairingLink
                                let code = Self.pastedCode(pairingCode)
                                pairingCode = ""
                                model.run({ try $0.joinPair(deployment: deployment, link: link, code: code) }) {
                                    model.pairing = true
                                }
                            }
                        }
                        .disabled(pairingCode.isEmpty || pairingLink.isEmpty)
                    }
                    Button("Back") {
                        pairingCode = ""
                        model.rootMode = nil
                    }
                }
            }
        }
    }

    @ViewBuilder private var createControls: some View {
        ForEach(model.oversized, id: \.key) { record in
            if model.choices.keepLocal.contains(record.key) {
                Button("Include \(record.name) Again") { model.choices.keepLocal.remove(record.key) }
            } else {
                OversizedNotice(record: record) { model.choices.exclude(record) }
            }
        }
        if !model.oversized.isEmpty {
            Button("Review Later") { model.rootMode = nil }
        }
        Button("Export public provisioning request…") {
            withDeployment { deployment in
                let choices = model.choices
                model.run({ try $0.prepareCreate(deployment: deployment, choices: choices.json()) }) { request in
                    model.provision = request
                    let panel = NSSavePanel()
                    panel.nameFieldStringValue = "Ararat Sync Provisioning.cbor"
                    if panel.runModal() == .OK, let url = panel.url {
                        do { try request.write(to: url, options: .atomic) }
                        catch { model.error = error.localizedDescription }
                    }
                }
            }
        }
        .disabled(model.oversized.contains { !$0.allowed || !model.choices.keepLocal.contains($0.key) })
        if model.provision != nil {
            Button("Import signed operator proof…") {
                withDeployment { deployment in
                    let panel = NSOpenPanel()
                    panel.allowsMultipleSelection = false
                    guard panel.runModal() == .OK, let url = panel.url else { return }
                    let choices = model.choices
                    model.run({
                        let handle = try FileHandle(forReadingFrom: url)
                        defer { try? handle.close() }
                        let proof = try handle.read(upToCount: 4097) ?? Data()
                        guard proof.count <= 4096 else { throw CoreError.Store(message: "The operator proof is too large.") }
                        return try $0.importProof(proof, deployment: deployment, choices: choices.json())
                    }) { model.preview = $0 }
                }
            }
        }
    }

    nonisolated static func pastedCode(_ value: String) -> String {
        value.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func previewCard(_ preview: SyncInitialPreview) -> some View {
        SyncReviewCard(preview: preview, notice: model.reviewNotice, choices: model.choices, update: model.refreshPreview, later: model.reviewLater, approve: model.approvePreview)
        .disabled(model.busy || model.status.receiving)
    }

    private var deviceCard: some View {
        card("Devices") {
            ForEach(model.status.devices, id: \.id) { device in
                HStack {
                    deviceLabel(device)
                    Spacer()
                    if device.own { Text("This Mac").foregroundStyle(.secondary) }
                }
            }
            if model.status.devices.contains(where: \.ackExpected) {
                DisclosureGroup("Survivor acknowledgments") {
                    ForEach(model.status.devices.filter(\.ackExpected), id: \.id) { device in
                        Label(deviceName(device.id), systemImage: device.acknowledged ? "checkmark.circle" : "clock")
                    }
                    Text("A Mac can still hold earlier data until it verifies the new epoch.")
                }
            }
            HStack {
                Button("Pair a Mac") {
                    model.run({ try $0.invite() }) { model.invite = $0; model.pairing = true }
                }
                .disabled(!model.status.membershipAvailable)
                Button("Show Recovery Phrase", action: model.revealPhrase)
            }
            .disabled(model.status.receiving)
        }
    }

    private var pairingCard: some View {
        card("Pair a Mac") {
            if let invite = model.invite {
                if let qr = qrCode(invite.link) {
                    Image(nsImage: qr).interpolation(.none).resizable().frame(width: 132, height: 132)
                        .accessibilityLabel("Pairing link QR code")
                }
                Text(invite.link).textSelection(.enabled)
                Text(invite.code).font(.system(.title3, design: .monospaced))
                Text("Expires at \(invite.expires.formatted(date: .omitted, time: .shortened)).")
            }
            if let identity = model.pairApproval {
                Text("Verify that both Macs show this device ID before approving.")
                Text(identity).font(.system(.caption, design: .monospaced)).textSelection(.enabled)
                if !model.busy, let notice = model.status.approvalNotice { Text(notice) }
                Button("Approve Pairing", action: model.approvePairing)
                    .disabled(model.status.receiving).accessibilityIdentifier("sync-approve-pairing")
            } else if !model.status.setupAvailable {
                Text("Waiting for the other Mac.")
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
            Text(deviceName(device.id))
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

    private func withDeployment(_ action: (SyncDeployment) -> Void) {
        guard let generation = WorkspaceSync.decodeBase64url(generation, count: 16),
              let key = WorkspaceSync.decodeBase64url(operatorKey, count: 32) else {
            model.error = "Enter a 22-character generation and a 43-character operator public key in unpadded base64url."
            return
        }
        action(SyncDeployment(origin: origin, generation: generation, operator: key))
    }

    @ViewBuilder private var deploymentFields: some View {
        TextField("Sync server origin", text: $origin)
        TextField("Deployment generation", text: $generation)
        TextField("Operator public key", text: $operatorKey)
        Text("Use unpadded base64url for the generation (22 characters) and public key (43 characters).")
            .font(.caption)
    }

    private func deviceName(_ id: Data) -> String {
        "Mac " + id.prefix(5).map { String(format: "%02x", $0) }.joined()
    }

    nonisolated static func invitationMessage(_ status: WorkspaceSyncStatus) -> String? {
        guard let reason = status.invitationFailure else { return status.invitationNotice }
        switch reason {
        case "Pairing authentication failed", "Invalid invitation or eight-digit code":
            return "Pairing failed. Update Ararat on both Macs, create a new invitation, and enter its code on the other Mac."
        default:
            guard let detail = knownStatusMessage(reason) else { return "Pairing failed. Create a new invitation and try again." }
            return reason == status.error ? "Pairing failed." : "Pairing failed. " + detail
        }
    }

    nonisolated static func statusMessage(_ error: String, pairing: Bool = false) -> String {
        if pairing && ["Invalid pinned deletion evidence", "Pairing anchor below collection floor",
                       "Collection floor below pairing anchor", "Unexpected CBOR tuple length", "Sponsor pin mismatch"].contains(error) {
            return "This Mac couldn’t finish pairing. Click Cancel Pairing, then create a new invitation on your other Mac."
        }
        return knownStatusMessage(error) ?? error.replacingOccurrences(of: "Relay", with: "Sync server").replacingOccurrences(of: "relay", with: "sync server")
    }

    nonisolated private static func knownStatusMessage(_ error: String) -> String? {
        switch error {
        case let reason where reason.hasPrefix("Waiting for the exclusive sync lease."):
            WorkspaceSyncStatus.otherMac
        case "This sync incarnation is fenced", "Writer fenced":
            WorkspaceSyncStatus.restored
        case "Unsupported sync envelope version", "Relay returned HTTP 426":
            "Sync is paused. Update Ararat to continue."
        case "Relay returned HTTP 507": "Sync server storage or write quota reached. Edits remain on this Mac."
        case "Relay returned HTTP 429": "The sync server is busy. Please retry later."
        case "Relay returned HTTP 401":
            "The sync server could not verify this Mac. Your edits stay on this Mac. Try again in five minutes. If this continues, check Devices on another Mac."
        case "Relay returned HTTP 403":
            "The sync server refused this Mac. It may have been removed from the group. Check Devices on another Mac. Your edits stay on this Mac."
        case "Signed roster no longer admits this device":
            "The signed roster confirms that this Mac was removed. Its local workspace is retained."
        case "Owner approval is for a different preview", "The local or remote inputs need a new preview approval":
            "The workspace changed. Choose Review Later, then open Review Workspace Merge and check your answers."
        case "Invalid schema-1 item membership", "Invalid record reference or membership clock at author's cut":
            "These tabs or link rules cannot be combined. Review your choices or undo the last change to the workspace, then try again."
        case "Expected fixed-width lowercase hex":
            "Ararat could not read a sync record. Update Ararat on both Macs and try again."
        case "Relay request failed":
            "Can’t reach the sync server. Check your internet connection and try syncing again."
        case "Invalid invitation or eight-digit code":
            "Enter the eight-digit code shown on the other Mac."
        case "Pairing authentication failed",
             "Pairing failed. Check the code, and make sure both Macs have the latest version of Ararat. Then create a new invitation.":
            "Check the code. Update Ararat on both Macs, create a new invitation and enter its eight-digit code."
        case "Invalid English recovery phrase", "Recovery requires 24 words":
            "Check all 24 words of your recovery phrase and enter them in order."
        case "Local sync clock is ahead of relay time", "Snapshot clock is ahead of relay time":
            "Check the date and time on both Macs and try syncing again."
        default: nil
        }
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
