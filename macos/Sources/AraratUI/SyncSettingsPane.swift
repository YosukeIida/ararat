import AppKit
import AraratKit
import CoreImage.CIFilterBuiltins
import LocalAuthentication
import SwiftUI

struct SyncRecordKey: Codable, Hashable, Sendable {
    let kind: String
    let schema: UInt32
    let id: String

    var label: String { "\(kind.replacingOccurrences(of: "_", with: " ").capitalized) \(id)" }
}

struct SyncSettingsChoices: Codable, Sendable {
    struct Resolution: Codable, Sendable {
        let key: SyncRecordKey
        let field: String
        let choice: String
    }

    var profiles: [String: String] = [:]
    var directories: [String: String] = [:]
    var spaces: [String: String] = [:]
    var values: [Resolution] = []
    var keepLocal: Set<SyncRecordKey> = []

    enum CodingKeys: String, CodingKey {
        case profiles, directories, spaces, values
        case keepLocal = "keep_local"
    }

    mutating func resolve(key: SyncRecordKey, field: String, choice: String) {
        values.removeAll { $0.key == key && $0.field == field }
        if choice == "Exclude" {
            keepLocal.insert(key)
        } else {
            values.append(.init(key: key, field: field, choice: choice))
        }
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
    @Published var oversized: [SyncRecordKey] = []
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
    @Published var mappingKind = "spaces"
    @Published var localID = ""
    @Published var sharedID = ""

    enum RootMode: Hashable { case create, phrase, pairing }
    private var auth: LAContext?
    private var authID: UUID?
    let sync: WorkspaceSync

    init(sync: WorkspaceSync) { self.sync = sync }

    func attach() {
        sync.observe { [weak self] event in
            guard let self else { return }
            switch event {
            case .status(let status): self.status = status
            case .preview(let preview): self.preview = preview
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
        sync.observe(nil)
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
            case .failure(CoreError.Store(let message)): self.error = message
            case .failure(let error): self.error = error.localizedDescription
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

    func refreshPreview() {
        let choices = choices
        run({ try $0.preview(choices: choices.json()) }) { self.preview = $0 }
    }

    func approvePreview() {
        guard let preview else { return }
        let choices = choices
        run({ try $0.approvePreview(preview, choices: choices.json()) }) { self.preview = nil }
    }

}

struct SyncSettingsPane: View {
    private struct MappingOption: Identifiable {
        let id: String
        let label: String
    }

    @StateObject private var model: SyncSettingsModel
    @State private var origin = "https://ararat-sync.iodine2.net"
    @State private var generation = ""
    @State private var operatorKey = ""
    @State private var recoveryPhrase = ""
    @State private var pairingLink = ""
    @State private var pairingCode = ""
    @State private var phraseStored = false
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
            if model.status.rotating || model.status.replacing || model.status.resumingPairing {}
            else if let preview = model.preview { previewCard(preview) }
            else if let devices = model.recoveryDevices { recoveryCard(devices) }
            else if model.status.setupAvailable && !model.status.publishing {
                card("First sync") { Button("Review Workspace Merge") { model.refreshPreview() } }
            }
            else if let restored = model.status.restoredWriter { restoredCard(restored) }
            else if model.status.active {
                deviceCard
                if let deployment = model.status.deployment {
                    card("Deployment details") {
                        LabeledContent("Relay origin", value: deployment.origin)
                        LabeledContent("Deployment generation", value: WorkspaceSync.base64url(deployment.generation))
                        LabeledContent("Operator public key", value: WorkspaceSync.base64url(deployment.operator))
                    }.textSelection(.enabled)
                }
            }
            else if !model.status.publishing { setupCard }
            if model.pairing || model.status.resumingPairing { pairingCard }
        }
        .background { SettingsMarker(id: "sync-settings") }
        .onAppear { model.attach() }
        .onDisappear {
            model.detach()
            recoveryPhrase = ""
            pairingCode = ""
        }
        .confirmationDialog("Treat this workspace as a restored copy?", isPresented: $restoreConfirmation) {
            Button("Fence Restored Writer") { model.run({ try $0.fenceRestoredCopy() }) }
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
        card("Connection") {
            Label(model.status.progress, systemImage: model.status.active ? "arrow.triangle.2.circlepath" : "pause.circle")
                .font(.headline)
            if let last = model.status.lastVerified {
                Text("Last verified \(last.formatted())").foregroundStyle(.secondary)
            }
            if let pending = model.status.pending {
                Text("\(pending.queued) queued · \(pending.sealed) awaiting independent verification")
                if pending.oversized > 0 { Text("\(pending.oversized) oversized edits are local only.") }
                if pending.paused { Text("Sync is paused. Local edits are retained.") }
            }
            if model.status.pinsPresent == false {
                Label("Independent rollback pins are missing. Verify the recovery choices before proceeding.",
                      systemImage: "exclamationmark.triangle")
            }
            if model.busy { ProgressView().controlSize(.small).accessibilityLabel("Working") }
            if let error = model.error ?? model.status.error {
                Text(statusMessage(error)).foregroundStyle(.red).textSelection(.enabled)
                    .background { SettingsMarker(id: "sync-error", text: statusMessage(error)) }
            }
            if let notice = model.status.invitationNotice {
                Text(notice).foregroundStyle(.red).textSelection(.enabled)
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
                    model.run({ try $0.preflight() }) { json in
                        model.oversized = (try? JSONDecoder().decode([SyncRecordKey].self, from: Data(json.utf8))) ?? []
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
                                let code = pairingCode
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
        if !model.oversized.isEmpty {
            Text("Select oversized records to keep on this Mac.")
            ForEach(model.oversized, id: \.self) { key in
                Toggle(key.label, isOn: Binding(get: { model.choices.keepLocal.contains(key) }, set: { keep in
                    if keep { model.choices.keepLocal.insert(key) } else { model.choices.keepLocal.remove(key) }
                }))
            }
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
        .disabled(!Set(model.oversized).isSubset(of: model.choices.keepLocal))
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

    private func previewCard(_ preview: SyncInitialPreview) -> some View {
        let values = ((try? JSONSerialization.jsonObject(with: Data(preview.previewJson.utf8))) as? [String: Any]) ?? [:]
        let conflicts = values["conflicts"] as? [[String: Any]] ?? []
        let incoming = (values["added"] as? [Any])?.count ?? 0
        let matched = (values["matched_spaces"] as? [Any])?.count ?? 0
        let markers = (values["markers"] as? [Any])?.count ?? 0
        let local = (values["local_only"] as? [Any])?.count ?? 0
        let rebound = (values["rebound"] as? [Any])?.count ?? 0
        let mapping = values["mapping_options"] as? [String: [String: [[String: String]]]] ?? [:]
        return card("Review first sync") {
            Text("\(incoming) additions · \(matched) matched spaces · \(rebound) reassigned · \(markers) deletion markers · \(local) local only")
            if !conflicts.isEmpty { Text("Resolve each conflict, then update the preview.") }
            ForEach(Array(conflicts.enumerated()), id: \.offset) { _, conflict in
                if let key = recordKey(conflict["key"]), let field = conflict["field"] as? String {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("\(key.label) · \(field)").font(.headline)
                        Text("This Mac: \(String(describing: conflict["local"] ?? ""))")
                        Text("Shared: \(String(describing: conflict["remote"] ?? ""))")
                        HStack {
                            ForEach(["Local", "Remote"] + ((conflict["keep_both"] as? Bool == true) ? ["KeepBoth"] : []) + ["Exclude"], id: \.self) { choice in
                                Button(conflictTitle(choice)) { model.choices.resolve(key: key, field: field, choice: choice) }
                                    .tint(selected(key: key, field: field, choice: choice) ? .accentColor : nil)
                            }
                        }
                    }
                }
            }
            ForEach((values["too_large"] as? [Any] ?? []).compactMap(recordKey), id: \.self) { key in
                Button("Keep \(key.label) on this Mac") { model.choices.keepLocal.insert(key) }
            }
            DisclosureGroup("Profile and space mapping") {
                Picker("Map", selection: $model.mappingKind) {
                    Text("Spaces").tag("spaces")
                    Text("Profiles").tag("profiles")
                    Text("Local directories").tag("directories")
                }
                .onChange(of: model.mappingKind) {
                    model.localID = ""
                    model.sharedID = ""
                }
                if model.mappingKind == "directories" {
                    mappingPicker("Shared profile", options: options(mapping["shared"]?["profiles"]), selection: $model.localID)
                    TextField("New local profile directory", text: $model.sharedID)
                } else {
                    mappingPicker("On this Mac", options: options(mapping["local"]?[model.mappingKind]), selection: $model.localID)
                    mappingPicker("Shared", options: options(mapping["shared"]?[model.mappingKind]), selection: $model.sharedID)
                }
                Button("Update Mapping") {
                    switch model.mappingKind {
                    case "profiles": model.choices.profiles[model.localID] = model.sharedID
                    case "directories": model.choices.directories[model.localID] = model.sharedID
                    default: model.choices.spaces[model.localID] = model.sharedID
                    }
                    model.refreshPreview()
                }
                .disabled(model.localID.isEmpty || model.sharedID.isEmpty)
            }
            HStack {
                Button("Update Preview") { model.refreshPreview() }
                Button("Review Later") {
                    model.run({ $0.closePreview() }) { model.preview = nil }
                }.disabled(model.status.publishing)
                Button("Enable Sync") { model.approvePreview() }
                    .disabled(!preview.readiness)
                    .accessibilityIdentifier("sync-approve-preview")
            }
        }
    }

    private var deviceCard: some View {
        card("Devices") {
            ForEach(model.status.devices, id: \.id) { device in
                HStack {
                    deviceLabel(device)
                    Spacer()
                    if device.own { Text("This Mac").foregroundStyle(.secondary) }
                    else {
                        Button("Remove…") { startRemoval([device.id]) }.disabled(!model.status.membershipAvailable)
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
            Button("Re-enroll Restored Copy…") { restoreConfirmation = true }
            if let candidates = model.candidates, !model.recoveryMode {
                removalReview(model.status.devices, candidates: candidates)
                Button("Confirm Rotation") {
                    let lost = Array(model.lost)
                    let keep = Array(model.keep)
                    model.run({ try $0.rotate(lost: lost, keep: keep) }) {
                        model.candidates = nil
                    }
                }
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
                .disabled((!model.lost.isEmpty && model.reviewCut && model.recoveryCut == nil)
                    || (model.recoveryReplacement?.replaced.map { !model.lost.contains($0) } ?? false))
            } else {
                Button("Review Devices") {
                    let lost = Array(model.lost)
                    model.run({ try $0.recoveryCandidates(lost: lost) }) { model.candidates = $0 }
                }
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
        ForEach(Array(model.recoveryStreams.enumerated()), id: \.element.device) { index, stream in
            TextField("\(deviceName(stream.device)) keep through (0–\(stream.head))",
                value: Binding(get: { model.recoveryStreams[index].keepThrough }, set: {
                    model.recoveryStreams[index].keepThrough = $0
                    model.recoveryCut = nil
                }), format: .number.grouping(.never))
        }
        Toggle("Reset the send clock to the verified relay time", isOn: $model.resetClock)
            .onChange(of: model.resetClock) { model.recoveryCut = nil }
        Button("Verify Recovery Cut") {
            let streams = model.recoveryStreams
            let reset = model.resetClock
            model.run({ try $0.verifyRecoveryCut(streams: streams, reset: reset) }) { model.recoveryCut = $0 }
        }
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
                }.accessibilityIdentifier("sync-approve-pairing")
            } else {
                Text("Waiting for the other Mac.")
            }
            Button("Cancel Pairing") {
                model.run({ try $0.cancelPairing() }) { model.closePairing() }
            }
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

    private func card<Content: View>(_ heading: String, marker: String? = nil, @ViewBuilder content: () -> Content) -> some View {
        SettingsGroupCard(heading: heading, marker: marker) {
            VStack(alignment: .leading, spacing: 10, content: content)
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .disabled(model.busy)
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
        TextField("Relay origin", text: $origin)
        TextField("Deployment generation", text: $generation)
        TextField("Operator public key", text: $operatorKey)
        Text("Use unpadded base64url for the generation (22 characters) and public key (43 characters).")
            .font(.caption)
    }

    private func recordKey(_ value: Any?) -> SyncRecordKey? {
        guard let value, let data = try? JSONSerialization.data(withJSONObject: value) else { return nil }
        return try? JSONDecoder().decode(SyncRecordKey.self, from: data)
    }

    private func selected(key: SyncRecordKey, field: String, choice: String) -> Bool {
        choice == "Exclude" ? model.choices.keepLocal.contains(key)
            : model.choices.values.contains { $0.key == key && $0.field == field && $0.choice == choice }
    }

    private func options(_ values: [[String: String]]?) -> [MappingOption] {
        (values ?? []).compactMap { value in
            guard let id = value["id"], let label = value["label"] else { return nil }
            return MappingOption(id: id, label: label)
        }
    }

    private func mappingPicker(_ title: String, options: [MappingOption], selection: Binding<String>) -> some View {
        Picker(title, selection: selection) {
            Text("Choose…").tag("")
            ForEach(options) { option in
                Text(option.label + " · " + String(option.id.prefix(8))).tag(option.id)
            }
        }
    }

    private func conflictTitle(_ choice: String) -> String {
        switch choice {
        case "Local": "This Mac"
        case "Remote": "Shared"
        case "KeepBoth": "Keep Both"
        default: "Keep Local Only"
        }
    }

    private func deviceName(_ id: Data) -> String {
        "Mac " + id.prefix(5).map { String(format: "%02x", $0) }.joined()
    }

    private func statusMessage(_ error: String) -> String {
        switch error {
        case "Relay returned HTTP 507": "Relay storage or write quota reached. Edits remain on this Mac."
        case "Relay returned HTTP 429": "The relay is rate limiting sync. Edits are queued for retry."
        case "Relay returned HTTP 401", "Relay returned HTTP 403":
            "The relay denied authorization. Edits remain on this Mac."
        case "Signed roster no longer admits this device":
            "The signed roster confirms that this Mac was removed. Its local workspace is retained."
        default: error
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
