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
    @Published var busy = false
    @Published var error: String?
    @Published var preview: SyncInitialPreview?
    @Published var choices = SyncSettingsChoices()
    @Published var oversized: [OversizedRecord] = []
    @Published var provision: Data?
    @Published var invite: WorkspaceSyncInvite?
    @Published var pairApproval: String?
    @Published var pairing = false
    @Published var phrase: String?
    @Published var recoveryDevices: [SyncDeviceStatus]?
    @Published var recoveryReplacement: WorkspaceRecoveryReview?
    @Published var replacement: WorkspaceReplacementReview?
    @Published var recoveryStreams: [SyncRecoveryStream] = []
    @Published var recoveryCut: SyncRecoveryCut?
    @Published var reviewCut = false
    @Published var resetClock = false
    @Published var candidates: [Data]?
    @Published var lost: Set<Data> = []
    @Published var keep: Set<Data> = []
    @Published var recoveryMode = false
    @Published var rootMode: RootMode?

    enum RootMode: Hashable { case create, phrase, pairing }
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
                if status.reset != nil {
                    preview = nil
                    choices = SyncSettingsChoices()
                    replacement = nil
                    error = nil
                    provision = nil
                    rootMode = nil
                }
                self.status = status
            case .preview(let preview, let answers):
                do {
                    self.choices = try SyncSettingsChoices.restored(preview, answers: answers)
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
        busy = true
        error = nil
        sync.perform(action) { [weak self] result in
            guard let self else { return }
            self.busy = false
            switch result {
            case .success(let value): accept(value)
            case .failure(let error): self.error = (error as? CoreError)?.storeMessage ?? error.localizedDescription
            }
        }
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

    func closePairing() {
        pairing = false
        invite = nil
        pairApproval = nil
    }

    func refreshPreview(_ next: SyncSettingsChoices) {
        run({ _ = try $0.preview(choices: next.json(), answers: JSONEncoder().encode(next.answers)) })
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
            let reason = status.active && error == "Relay request failed"
                ? "Can’t reach the sync server. Ararat will retry automatically."
                : SyncSettingsPane.statusMessage(error)
            Text(verbatim: reason).foregroundStyle(waiting || status.rejected || status.stalled ? Color.primary : Color.red).textSelection(.enabled)
                .background { SettingsMarker(id: "sync-error", text: reason) }
        }
        if let last = status.lastVerified {
            Text("Last checked \(last.formatted())").foregroundStyle(.secondary)
        }
    }
}

struct SyncResetConfirmation: View {
    let unfinished: Bool
    let cancel: () -> Void
    let confirm: () -> Void

    var body: some View {
        let warning = unfinished ? " If this is the only Mac in the group, you won’t be able to use this group again." : ""
        VStack(alignment: .leading, spacing: 16) {
            Text("Reset sync on this Mac?").font(.headline)
            Text("Ararat will delete the sync keys and settings on this Mac. Your tabs and unsent edits will stay on this Mac. Other Macs won’t change.\(warning) You can then set up sync again.")
            HStack {
                Spacer()
                Button("Cancel", action: cancel).keyboardShortcut(.defaultAction)
                Button("Reset Sync on This Mac", role: .destructive, action: confirm)
            }
            .background {
                Button("", action: cancel)
                    .keyboardShortcut(.cancelAction)
                    .opacity(0)
                    .frame(width: 0, height: 0)
                    .accessibilityHidden(true)
            }
        }
        .padding(24)
        .frame(width: 504)
        .onExitCommand(perform: cancel)
    }
}

struct SyncSettingsPane: View {


    @StateObject private var model: SyncSettingsModel
    @State private var origin = "https://ararat-sync.iodine2.net"
    @State private var generation = ""
    @State private var operatorKey = ""
    @State private var recoveryPhrase = ""
    @State private var pairingLink = ""
    @State private var pairingCode = ""
    @State private var phraseStored = false
    @State private var resetConfirmation: SyncReset?
    @State private var restoreConfirmation = false

    init(sync: WorkspaceSync) {
        self.init(model: SyncSettingsModel(sync: sync))
    }

    init(model: @autoclosure @escaping () -> SyncSettingsModel) {
        _model = StateObject(wrappedValue: model())
    }

    var body: some View {
        VStack(alignment: .leading, spacing: SettingsMetrics.cardGap) {
            statusCard
            if let reset = model.status.reset {
                card("Restore sync") {
                    Text(reset.unfinished ? "This group didn’t finish its first sync." : "This Mac was removed from the sync group.")
                    Button("Reset Sync on This Mac…") { resetConfirmation = reset }
                }
            }
            else if model.status.rotating || model.status.replacing || model.status.resumingPairing {}
            else if let preview = model.preview { previewCard(preview) }
            else if let devices = model.recoveryDevices { recoveryCard(devices) }
            else if model.status.setupAvailable && (!model.status.publishing || model.status.reviewingPublication) {
                card("First sync") {
                    Button("Review Workspace Merge") { model.run({ try $0.resumePreview() }) }
                        .disabled(model.status.receiving)
                }
            }
            else if let restored = model.status.restoredWriter { restoredCard(restored) }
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
        .background { SettingsMarker(id: "sync-settings") }
        .onAppear { model.attach() }
        .onChange(of: model.status.reset) { _, reset in
            resetConfirmation = nil
            if reset != nil {
                recoveryPhrase = ""
                pairingLink = ""
                pairingCode = ""
                generation = ""
                operatorKey = ""
            }
        }
        .onDisappear {
            model.detach()
            recoveryPhrase = ""
            pairingCode = ""
        }
        .sheet(isPresented: Binding(
            get: { resetConfirmation != nil }, set: { if !$0 { resetConfirmation = nil } }
        )) {
            if let reset = resetConfirmation {
                SyncResetConfirmation(unfinished: reset.unfinished, cancel: { resetConfirmation = nil }) {
                    resetConfirmation = nil
                    model.run { try $0.resetSync(reset) }
                }
            }
        }
        .confirmationDialog("Treat this workspace as a restored copy?", isPresented: $restoreConfirmation) {
            Button("Fence Restored Writer") { model.run({ try $0.fenceRestoredCopy() }) }
                .disabled(model.status.receiving)
        } message: {
            Text("The current writer will stop uploading. Review and approve a replacement before it can sync again.")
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
            if let capacity = model.status.capacityMessage, !model.status.authorizationRefused {
                Text(verbatim: capacity).textSelection(.enabled)
            }
            if let retry = model.status.retryAt, !model.status.authorizationRefused {
                Text("Ararat will try again at \(retry.formatted(date: .omitted, time: .standard)).")
            }
            if model.status.pinsPresent == false {
                Label("Independent rollback pins are missing. Verify the recovery choices before proceeding.",
                      systemImage: "exclamationmark.triangle")
            }
            if model.busy { ProgressView().controlSize(.small).accessibilityLabel("Working") }
            if let folder = model.status.blockedFolder {
                Button("Show Profile Folder in Finder") { NSWorkspace.shared.activateFileViewerSelecting([folder]) }
            }
            if let error = model.error, error != model.status.error {
                Text(Self.statusMessage(error)).foregroundStyle(.primary).textSelection(.enabled)
                    .background { SettingsMarker(id: "sync-error", text: Self.statusMessage(error)) }
            }
            if model.status.canRetry {
                Button("Retry") { model.run { $0.retry() } }.disabled(model.busy || model.status.receiving)
            }
            SyncHeldEdits(model: model)
            if let notice = model.status.invitationNotice {
                Text(Self.statusMessage(notice)).foregroundStyle(.red).textSelection(.enabled)
                    .background { SettingsMarker(id: "sync-invitation-notice", text: Self.statusMessage(notice)) }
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
                Button("Join with a recovery phrase") { model.rootMode = .phrase }
                    .id("sync-join")
                Button("Pair with another Mac") { model.rootMode = .pairing }
            }
            if let mode = model.rootMode {
                if !model.pairing {
                    deploymentFields
                    if mode == .create { createControls }
                    if mode == .phrase {
                        phraseRecoveryControls
                    }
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
                        recoveryPhrase = ""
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
        SyncReviewCard(preview: preview, choices: model.choices, update: model.refreshPreview, later: {
            model.run({ $0.closePreview() }) {
                model.preview = nil
                model.choices = SyncSettingsChoices()
            }
        }, approve: model.approvePreview)
        .disabled(model.busy || model.status.receiving)
    }

    private var deviceCard: some View {
        card("Devices") {
            ForEach(model.status.devices, id: \.id) { device in
                HStack {
                    deviceLabel(device)
                    Spacer()
                    if device.own { Text("This Mac").foregroundStyle(.secondary) }
                    else {
                        Button("Remove…") { startRemoval([device.id]) }
                            .disabled(model.status.receiving || !model.status.membershipAvailable)
                    }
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
                Button("Change Recovery Phrase…") { startRemoval([]) }
                    .disabled(!model.status.membershipAvailable)
            }
            .disabled(model.status.receiving)
            Button("Re-enroll Restored Copy…") { restoreConfirmation = true }
                .disabled(model.status.receiving)
            if let candidates = model.candidates, !model.recoveryMode {
                removalReview(model.status.devices, candidates: candidates)
                Button("Confirm Rotation") {
                    let lost = Array(model.lost)
                    let keep = Array(model.keep)
                    model.run({ try $0.rotate(lost: lost, keep: keep) }) {
                        model.candidates = nil
                    }
                }
                .disabled(model.status.receiving)
            }
        }
    }

    private func recoveryCard(_ devices: [SyncDeviceStatus]) -> some View {
        card("Recover workspace") {
            Text("Name any lost Macs. Confirm the devices that will retain access before continuing.")
            if let review = model.recoveryReplacement, let old = review.replaced {
                Text("Confirm the device being replaced and the fresh writer that will take its place.")
                Text("Restored writer " + fullID(old)).textSelection(.enabled)
                Text("Replacement writer " + fullID(review.replacement)).textSelection(.enabled)
            }
            ForEach(devices, id: \.id) { device in
                Toggle(isOn: Binding(get: { model.lost.contains(device.id) }, set: { lost in
                    if lost { model.lost.insert(device.id) } else { model.lost.remove(device.id) }
                    model.candidates = nil
                })) { deviceLabel(device) }
            }
            if let candidates = model.candidates {
                removalReview(devices, candidates: candidates)
                if !model.lost.isEmpty {
                    Toggle("Choose a verified prefix or correct the clock", isOn: $model.reviewCut)
                        .onChange(of: model.reviewCut) { model.recoveryCut = nil }
                    if model.reviewCut { recoveryCutControls }
                }
                Button("Confirm Recovery") {
                    let lost = Array(model.lost)
                    let keep = Array(model.keep)
                    let cut = model.reviewCut && !lost.isEmpty ? model.recoveryCut : nil
                    model.run({ try $0.confirmRecovery(lost: lost, keep: keep, cut: cut) }) {
                        model.recoveryDevices = nil
                        model.candidates = nil
                        model.recoveryMode = false
                        model.preview = $0
                    }
                }
                .disabled(model.status.receiving || (!model.lost.isEmpty && model.reviewCut && model.recoveryCut == nil)
                    || (model.recoveryReplacement?.replaced.map { !model.lost.contains($0) } ?? false))
            } else {
                Button("Review Devices") {
                    let lost = Array(model.lost)
                    model.run({ try $0.recoveryCandidates(lost: lost) }) { model.candidates = $0 }
                }
                .disabled(model.status.receiving)
            }
        }
    }

    private var phraseRecoveryControls: some View {
        Group {
            SecureField("24-word recovery phrase", text: $recoveryPhrase)
            Button("Review Recovery") {
                withDeployment { deployment in
                    let phrase = recoveryPhrase
                    recoveryPhrase = ""
                    model.run({ try $0.recoveryPreview(phrase: phrase, deployment: deployment) }) { review in
                        guard let review else {
                            model.recoveryDevices = nil
                            model.recoveryMode = false
                            return
                        }
                        model.recoveryDevices = review.devices
                        model.recoveryReplacement = review
                        model.lost = []
                        model.keep = []
                        model.candidates = nil
                        model.recoveryStreams = []
                        model.recoveryCut = nil
                        model.reviewCut = false
                        model.resetClock = false
                        model.recoveryMode = true
                    }
                }
            }
            .disabled(recoveryPhrase.isEmpty)
            if let reset = model.status.candidateReset {
                Button("Reset Sync on This Mac…") { resetConfirmation = reset }
            }
        }
    }

    private func restoredCard(_ restored: SyncRestoredWriter) -> some View {
        card("Restore sync") {
            Text("Stored writer " + fullID(restored.device)).textSelection(.enabled)
            if restored.pinsSurvived {
                Text("The independent pins survived. The replacement must verify a history that reaches them.")
            } else {
                Text("The independent pins are missing. Recovery can verify the signed history it receives, but cannot detect a withheld later history. Your local copy is backed up for review.")
            }
            if let review = model.replacement {
                Text("Replace " + fullID(review.old)).textSelection(.enabled)
                Text("With " + fullID(review.new)).textSelection(.enabled)
                Button("Confirm Writer Replacement") {
                    model.run({ try $0.confirmRestoredReplacement() }) { model.replacement = nil }
                }
            } else {
                Button("Review Replacement With This Mac’s Key") {
                    model.run({ try $0.reviewRestoredReplacement() }) { model.replacement = $0 }
                }
                DisclosureGroup("Use the recovery phrase instead") {
                    deploymentFields
                    phraseRecoveryControls
                }
            }
        }
    }

    @ViewBuilder private var recoveryCutControls: some View {
        Button("Load Current Stream Heads") {
            model.run({ try $0.recoveryStreams() }) {
                model.recoveryStreams = $0
                model.recoveryCut = nil
            }
        }
        .disabled(model.status.receiving)
        ForEach(Array(model.recoveryStreams.enumerated()), id: \.element.device) { index, stream in
            TextField("\(deviceName(stream.device)) keep through (0–\(stream.head))",
                value: Binding(get: { model.recoveryStreams[index].keepThrough }, set: {
                    model.recoveryStreams[index].keepThrough = $0
                    model.recoveryCut = nil
                }), format: .number.grouping(.never))
        }
        Toggle("Reset the send clock to the verified sync server time", isOn: $model.resetClock)
            .onChange(of: model.resetClock) { model.recoveryCut = nil }
        Button("Verify Recovery Cut") {
            let streams = model.recoveryStreams
            let reset = model.resetClock
            model.run({ try $0.verifyRecoveryCut(streams: streams, reset: reset) }) { model.recoveryCut = $0 }
        }
        .disabled(model.status.receiving)
        if let cut = model.recoveryCut {
            ForEach(cut.streams.filter { $0.keepThrough < $0.head }, id: \.device) { stream in
                Text("\(deviceName(stream.device)) excludes entries \(stream.keepThrough + 1) through \(stream.head).")
            }
            if let reset = cut.resetMillis {
                Text("New clock floor \(Date(timeIntervalSince1970: Double(reset) / 1000).formatted()).")
            }
        }
    }

    private func fullID(_ data: Data) -> String {
        data.map { String(format: "%02x", $0) }.joined()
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
                Button("Approve Pairing") {
                    model.run({ try $0.approvePairing() }) { model.pairApproval = nil }
                }.disabled(model.status.receiving).accessibilityIdentifier("sync-approve-pairing")
            } else {
                Text("Waiting for the other Mac.")
            }
            Button("Cancel Pairing") {
                model.run({ try $0.cancelPairing() }) { model.closePairing() }
            }
            .disabled(model.status.receiving)
        }
    }

    @ViewBuilder private func removalReview(_ devices: [SyncDeviceStatus], candidates: [Data]) -> some View {
        if !candidates.isEmpty {
            Text("These devices lose access unless you choose to keep them. A listed device may be one of your Macs.")
            ForEach(devices.filter { candidates.contains($0.id) }, id: \.id) { device in
                if model.lost.contains(device.id) {
                    deviceLabel(device)
                } else {
                    Toggle(isOn: Binding(get: { model.keep.contains(device.id) }, set: { keep in
                        if keep { model.keep.insert(device.id) } else { model.keep.remove(device.id) }
                    })) { deviceLabel(device) }
                }
            }
        }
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

    private func startRemoval(_ lost: [Data]) {
        model.lost = Set(lost)
        model.keep = []
        model.run({ try $0.removalCandidates(lost: lost) }) { model.candidates = $0 }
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

    nonisolated static func statusMessage(_ error: String) -> String {
        switch error {
        case let reason where reason.hasPrefix("Waiting for the exclusive sync lease."):
            WorkspaceSyncStatus.otherMac
        case "This sync incarnation is fenced", "Writer fenced":
            WorkspaceSyncStatus.restored
        case "Unsupported sync envelope version", "Relay returned HTTP 426":
            "Sync is paused. Update Ararat to continue."
        case "Relay returned HTTP 507": "Sync server storage or write quota reached. Edits remain on this Mac."
        case "Relay returned HTTP 429": "The sync server is busy. Ararat will retry automatically."
        case "Relay returned HTTP 401", "Relay returned HTTP 403":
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
        default: error.replacingOccurrences(of: "Relay", with: "Sync server").replacingOccurrences(of: "relay", with: "sync server")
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
