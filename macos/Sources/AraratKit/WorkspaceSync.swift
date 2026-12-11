import AppKit
import CryptoKit
import Foundation
import Security

protocol SyncCredentialSlot {
    var activated: Bool { get }
    func read() throws -> Data?
    func save(_ data: Data) throws
}

struct KeychainSyncCredentials: SyncCredentialSlot {
    private let account: String
    private var marker: String { "sync-activated-" + account }

    init(path: String) {
        let url = URL(fileURLWithPath: path).standardizedFileURL.resolvingSymlinksInPath()
        account = SHA256.hash(data: Data(url.path.utf8)).map { String(format: "%02x", $0) }.joined()
    }

    var activated: Bool { UserDefaults.standard.bool(forKey: marker) }

    private var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "net.iodine2.ararat.sync-credentials",
            kSecAttrAccount as String: account,
            kSecAttrSynchronizable as String: false,
            kSecUseDataProtectionKeychain as String: true,
        ]
    }

    func read() throws -> Data? {
        var lookup = query
        lookup[kSecReturnData as String] = true
        lookup[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(lookup as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = result as? Data else {
            throw CoreError.Store(message: "Could not read sync credentials (\(status)).")
        }
        return data
    }

    func save(_ data: Data) throws {
        let value = [kSecValueData as String: data]
        var status = SecItemUpdate(query as CFDictionary, value as CFDictionary)
        if status == errSecItemNotFound {
            var entry = query.merging(value) { _, value in value }
            entry[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(entry as CFDictionary, nil)
        }
        guard status == errSecSuccess else {
            throw CoreError.Store(message: "Could not save sync credentials (\(status)).")
        }
        UserDefaults.standard.set(true, forKey: marker)
    }
}

public struct WorkspaceSyncStatus: Sendable {
    public var active = false
    public var publishing = false
    public var setupAvailable = false
    public var membershipAvailable = false
    public var progress = "Sync is off"
    public var lastVerified: Date?
    public var pending: SyncPending?
    public var devices: [SyncDeviceStatus] = []
    public var firstVerified: [Data: Date] = [:]
    public var epoch: UInt64 = 1
    public var pinsPresent: Bool?
    public var error: String?

    public init() {}
}

public struct WorkspaceSyncInvite: Sendable {
    public let link: String
    public let code: String
    public let expires: Date
}

public enum WorkspaceSyncEvent: Sendable {
    case status(WorkspaceSyncStatus)
    case preview(SyncInitialPreview)
    case sponsorApproval(String)
    case joinApproval(String)
    case pairingFinished
    case phraseCreated
}

enum SyncPairPhase {
    case sponsorWait(SyncGroupAction, SyncPairingInvitation)
    case sponsorKe3(SyncGroupAction, SyncPairingInvitation)
    case sponsorCandidate(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel)
    case sponsorConfirm(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel, Data)
    case sponsorCommit(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel)
    case joinWait(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncPairingJoiner)
    case joinTarget(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncJoinerChannel)
    case joinConfirm(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncJoinerChannel, Data)
    case joinCommit(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing)
}

public final class WorkspaceSync: @unchecked Sendable {
    private struct SavedGroup: Codable {
        var credentials: Data
        let backup: String
        let creator: Bool
    }

    private let store: WorkspaceStore
    private let platform: any SyncPlatform
    private let slot: any SyncCredentialSlot
    private let path: String
    private let queue = DispatchQueue(label: "Ararat.sync")
    private let installed: () -> Void
    private var observer: (@MainActor @Sendable (WorkspaceSyncEvent) -> Void)?
    private var status = WorkspaceSyncStatus()
    private var timer: DispatchSourceTimer?
    private var nextSync = ContinuousClock.now
    private var failures = 0
    private var backup: String?
    private var creator = false
    private var reapproval = false
    private var lease: SyncLeaseAction?
    private var genesis: SyncGenesisAction?
    private var group: SyncGroupAction?
    private var recovery: SyncRecoveryAction?
    private var rotation: SyncGroupAction?
    private var pendingPreview: SyncInitialPreview?
    private var visiblePairApproval: WorkspaceSyncEvent?
    private var pair: SyncPairPhase?
    private var pairDeadline: ContinuousClock.Instant?

    init(store: WorkspaceStore, path: String, platform: any SyncPlatform,
         slot: any SyncCredentialSlot, installed: @escaping () -> Void) {
        self.store = store
        self.path = path
        self.platform = platform
        self.slot = slot
        self.installed = installed
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now(), repeating: .seconds(5), leeway: .seconds(1))
        timer.setEventHandler { [weak self] in self?.tick() }
        self.timer = timer
        timer.resume()
    }

    deinit { timer?.cancel() }

    public func observe(_ receive: (@MainActor @Sendable (WorkspaceSyncEvent) -> Void)?) {
        queue.async {
            self.observer = receive
            self.emit(.status(self.status))
            if let preview = self.pendingPreview { self.emit(.preview(preview)) }
            if let approval = self.visiblePairApproval { self.emit(approval) }
        }
    }

    public func perform<T: Sendable>(_ action: @escaping @Sendable (WorkspaceSync) throws -> T,
                                     complete: @escaping @MainActor @Sendable (Result<T, Error>) -> Void) {
        queue.async {
            let result = Result { try action(self) }
            DispatchQueue.main.async { complete(result) }
        }
    }

    private func emit(_ event: WorkspaceSyncEvent) {
        guard let observer else { return }
        DispatchQueue.main.async { observer(event) }
    }

    private var savedGroup: SavedGroup {
        get throws {
            guard let data = try slot.read() else { throw invalid("Device credentials are unavailable.") }
            return try JSONDecoder().decode(SavedGroup.self, from: data)
        }
    }

    private func invalid(_ message: String) -> CoreError { .Store(message: message) }

    private func message(_ error: Error) -> String {
        if case let CoreError.Store(message) = error { return message }
        return error.localizedDescription
    }

    private func failed(_ error: Error) {
        status.error = message(error)
        status.membershipAvailable = false
        failures = min(failures + 1, 6)
        nextSync = .now.advanced(by: .seconds(Double(3 << failures) + Double.random(in: 0...3)))
        emit(.status(status))
    }

    private func nextBackup() throws -> String {
        let directory = URL(fileURLWithPath: path).deletingLastPathComponent().appendingPathComponent("Sync Backups")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        return directory.appendingPathComponent(UUID().uuidString + ".sqlite").path
    }

    private func tick() {
        if let deadline = pairDeadline, ContinuousClock.now >= deadline {
            stopPairing()
            failed(invalid("The pairing invitation expired."))
        } else if pair != nil {
            do { try advancePair() }
            catch {
                stopPairing()
                failed(error)
            }
        }
        guard slot.activated || store.syncActive(), ContinuousClock.now >= nextSync else { return }
        do {
            status.active = store.syncActive()
            status.publishing = try store.syncInitialLease() != nil
            status.setupAvailable = !status.active
            if status.publishing && !reapproval {
                try publish()
            } else if status.active {
                try cycle()
            }
            status.error = nil
            failures = 0
            nextSync = .now.advanced(by: .seconds(status.publishing ? 5 : 15))
            emit(.status(status))
        } catch {
            failed(error)
        }
    }

    private func cycle() throws {
        var saved = try savedGroup
        let data = saved.credentials
        status.pinsPresent = try store.syncPinsAvailable()
        status.pending = try store.syncPending()
        let before = store.syncInstallCount()
        defer {
            if before != store.syncInstallCount() { installed() }
        }
        _ = try runCredentialSync(workspace: store, window: "", bytes: data, platform: platform)
        status.lastVerified = Date()
        status.progress = try store.syncWriterProgress()
        status.pending = try store.syncPending()
        let updated = try restoreSyncGroup(bytes: data, platform: platform)
        let epoch = updated.epochNumber()
        var devices = try updated.deviceStatus(platform: platform)
        if devices.contains(where: { $0.own && $0.ackExpected && !$0.acknowledged }), status.epoch != epoch {
            try updated.ackEpoch(platform: platform)
            devices = try updated.deviceStatus(platform: platform)
        }
        let updatedBytes = try updated.credentialBytes()
        if updatedBytes != data {
            saved.credentials = updatedBytes
            try slot.save(JSONEncoder().encode(saved))
        }
        group = updated
        status.devices = devices
        status.epoch = epoch
        status.membershipAvailable = try store.syncCanChangeMembership()
        recordAdmissionDates(devices)
    }

    private func requireGroup() throws -> SyncGroupAction {
        if let group { return group }
        let saved = try savedGroup
        let existing = try restoreSyncGroup(bytes: saved.credentials, platform: platform)
        backup = saved.backup
        creator = saved.creator
        group = existing
        return existing
    }

    private func publish() throws {
        let group = try requireGroup()
        if lease == nil, let id = try store.syncInitialLease() {
            lease = try group.resumeInitial(id: id, platform: platform)
        }
        guard let lease else { throw invalid("The initial publication lease is unavailable.") }
        switch try group.initialStep(workspace: store, lease: lease, window: "", platform: platform) {
        case .sent:
            status.progress = "Storage accepted"
        case .needsLease:
            self.lease = nil
        case .needsApproval(let preview):
            self.lease = nil
            reapproval = true
            pendingPreview = preview
            emit(.preview(preview))
            status.progress = "Review the updated preview"
        case .installed:
            self.lease = nil
            status.publishing = false
            status.active = true
            status.progress = "Independently verified"
            status.lastVerified = Date()
            installed()
            if creator { emit(.phraseCreated) }
        }
    }

    public func preflight() throws -> String { try store.initialSyncPreflight() }

    public func prepareCreate(deployment: SyncDeployment, choices: String) throws -> Data {
        _ = try slot.read()
        guard !slot.activated else { throw invalid("This workspace already has sync credentials.") }
        let path = try nextBackup()
        let action = try store.prepareSyncGenesis(origin: deployment.origin, generation: deployment.generation,
                                                  backup: path, choices: choices)
        backup = path
        creator = true
        genesis = action
        return action.provisionRequest()
    }

    public func importProof(_ proof: Data, deployment: SyncDeployment, choices: String) throws -> SyncInitialPreview {
        guard let genesis else { throw invalid("Prepare a provisioning request first.") }
        return try preparePreview(genesis.confirmProvision(operatorKey: deployment.operator, proof: proof, platform: platform),
                                  choices: choices)
    }

    private func preparePreview(_ action: SyncGroupAction, choices: String) throws -> SyncInitialPreview {
        if backup == nil {
            let path = try nextBackup()
            try store.initialSyncBackup(path: path)
            backup = path
        }
        guard let backup else { throw invalid("The local backup is unavailable.") }
        let saved = SavedGroup(credentials: try action.credentialBytes(), backup: backup, creator: creator)
        try slot.save(JSONEncoder().encode(saved))
        group = action
        status.setupAvailable = true
        emit(.status(status))
        return try preview(choices: choices)
    }

    public func preview(choices: String) throws -> SyncInitialPreview {
        let group = try requireGroup()
        guard let backup else { throw invalid("The local backup is unavailable.") }
        let preview = try group.initialPreview(workspace: store, backup: backup, choices: choices, platform: platform)
        pendingPreview = preview
        return preview
    }

    public func closePreview() { pendingPreview = nil }

    public func approvePreview(_ preview: SyncInitialPreview, choices: String) throws {
        guard preview.readiness, let backup else { throw invalid("Resolve the preview choices first.") }
        let group = try requireGroup()
        let lease = try group.initialAcquire(platform: platform)
        if reapproval {
            try group.initialReapprove(workspace: store, lease: lease, approval: preview.approval, choices: choices, platform: platform)
        } else {
            try group.initialBegin(workspace: store, lease: lease,
                approved: SyncInitialApproval(backup: backup, approval: preview.approval, choices: choices, creator: creator),
                platform: platform)
        }
        self.lease = lease
        pendingPreview = nil
        reapproval = false
        status.publishing = true
        status.progress = "Queued for publication"
        emit(.status(status))
        nextSync = .now
    }

    public func showPhrase() throws -> String { try requireGroup().recoveryPhrase() }

    public func recoveryPreview(phrase: String, deployment: SyncDeployment) throws -> [SyncDeviceStatus] {
        _ = try slot.read()
        guard !slot.activated else { throw invalid("This workspace already has sync credentials.") }
        let path = try nextBackup()
        try store.initialSyncBackup(path: path)
        backup = path
        let action = try SyncDeviceAction.generate().startRecovery(phrase: phrase, origin: deployment.origin,
            generation: deployment.generation, operator: deployment.operator, platform: platform)
        recovery = action
        let devices = action.recoveryDevices()
        recordAdmissionDates(devices)
        emit(.status(status))
        return devices
    }

    public func recoveryCandidates(lost: [Data]) throws -> [Data] {
        guard let recovery else { throw invalid("Enter the recovery phrase first.") }
        return try recovery.recoveryCandidates(namedLost: lost)
    }

    public func confirmRecovery(lost: [Data], keep: [Data]) throws -> SyncInitialPreview {
        guard let recovery else { throw invalid("Enter the recovery phrase first.") }
        let action: SyncGroupAction
        if lost.isEmpty {
            action = try recovery.add(platform: platform)
        } else {
            action = try recovery.rotate(selection: SyncRecoverySelection(lost: lost, keep: keep, cutoffCbor: nil, resetMillis: nil),
                                         platform: platform)
        }
        creator = false
        let preview = try preparePreview(action, choices: "{}")
        self.recovery = nil
        return preview
    }

    public func removalCandidates(lost: [Data]) throws -> [Data] {
        try requireMembershipWriter()
        let current = try requireGroup()
        let candidates = try current.removalCandidates(lost: lost)
        rotation = current
        return candidates
    }

    public func rotate(lost: [Data], keep: [Data]) throws {
        guard let rotation else { throw invalid("Review the removal candidates first.") }
        try rotation.rotatePhrase(workspace: store, lost: lost, keep: keep, platform: platform)
        self.rotation = nil
        nextSync = .now
        try cycle()
        emit(.status(status))
    }

    public func invite() throws -> WorkspaceSyncInvite {
        try requireMembershipWriter()
        let group = try requireGroup()
        let invite = try group.createInvitation(platform: platform)
        pair = .sponsorWait(group, invite)
        pairDeadline = .now.advanced(by: .seconds(300))
        return WorkspaceSyncInvite(link: "ararat-sync:" + Self.rendezvousText(invite.rendezvous),
                                   code: invite.code, expires: Date(timeIntervalSince1970: Double(invite.expires)))
    }

    public static func rendezvousText(_ data: Data) -> String {
        data.base64EncodedString().replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }

    public func joinPair(deployment: SyncDeployment, link: String, code: String) throws {
        _ = try slot.read()
        guard !slot.activated else { throw invalid("This workspace already has sync credentials.") }
        let id = link.hasPrefix("ararat-sync:") ? String(link.dropFirst("ararat-sync:".count)) : link
        guard let rendezvous = Data(base64Encoded: id.replacingOccurrences(of: "-", with: "+")
            .replacingOccurrences(of: "_", with: "/") + "=="), rendezvous.count == 16,
              Self.rendezvousText(rendezvous) == id else { throw invalid("Enter a valid pairing link or rendezvous ID.") }
        let path = try nextBackup()
        try store.initialSyncBackup(path: path)
        backup = path
        let device = try SyncDeviceAction.generate()
        let reservation = try device.reserveInvitation(deployment: deployment, rendezvous: rendezvous, platform: platform)
        let started = try startSyncPairing(rendezvous: rendezvous, code: code, expires: reservation.expires, now: reservation.now)
        try device.sendPairingStart(deployment: deployment, rendezvous: rendezvous, slot: reservation.slot, ke1: started.ke1, platform: platform)
        pair = .joinWait(deployment, rendezvous, device, reservation, started.joiner)
        pairDeadline = .now.advanced(by: .seconds(min(reservation.expires - reservation.now, 300)))
    }

    public func stopPairing() {
        pair = nil
        pairDeadline = nil
        visiblePairApproval = nil
        emit(.pairingFinished)
    }

    public func approvePairing() throws {
        switch pair {
        case .sponsorConfirm(let group, let invite, let channel, let candidate):
            try requireMembershipWriter()
            let message = try channel.confirm(candidate: candidate, group: group, now: group.relaySeconds(platform: platform))
            try group.pairingSend(rendezvous: invite.rendezvous, ordinal: 2, payload: message, platform: platform)
            pair = .sponsorCommit(group, invite, channel)
        case .joinConfirm(let deployment, let rendezvous, let device, let reservation, let channel, let target):
            let time = try device.pairingSeconds(deployment: deployment, platform: platform)
            let message = try channel.confirm(workspace: store, device: device, target: target, now: time)
            try device.pairingSend(deployment: deployment, rendezvous: rendezvous, slot: reservation.slot, ordinal: 4,
                                   payload: message, platform: platform)
            pair = .joinCommit(deployment, rendezvous, device, reservation)
        default:
            throw invalid("There is no pairing approval pending.")
        }
        visiblePairApproval = nil
    }

    private func advancePair() throws {
        switch pair {
        case .sponsorWait(let group, let invite):
            if let first = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 1, platform: platform) {
                let reply = try invite.sponsor.startReserved(payload: first, now: group.relaySeconds(platform: platform))
                try group.pairingSend(rendezvous: invite.rendezvous, ordinal: 1, payload: reply, platform: platform)
                pair = .sponsorKe3(group, invite)
            }
        case .sponsorKe3(let group, let invite):
            if let last = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 2, platform: platform) {
                let channel = try invite.sponsor.finish(ke3: last, now: group.relaySeconds(platform: platform))
                pair = .sponsorCandidate(group, invite, channel)
            }
        case .sponsorCandidate(let group, let invite, let channel):
            if let payload = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 3, platform: platform) {
                let candidate = try channel.candidate(payload: payload, now: group.relaySeconds(platform: platform))
                pair = .sponsorConfirm(group, invite, channel, candidate)
                let approval = WorkspaceSyncEvent.sponsorApproval(try syncCandidateCode(candidate: candidate))
                visiblePairApproval = approval
                emit(approval)
            }
        case .sponsorCommit(let group, let invite, let channel):
            try requireMembershipWriter()
            if let proof = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 4, platform: platform) {
                _ = try channel.admit(payload: proof, group: group, platform: platform)
                stopPairing()
                nextSync = .now
            }
        case .joinWait(let deployment, let id, let device, let reservation, let joiner):
            if let reply = try device.pairingInbox(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 1, platform: platform) {
                let time = try device.pairingSeconds(deployment: deployment, platform: platform)
                let finished = try joiner.finish(ke2: reply, now: time)
                try device.pairingSend(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 2, payload: finished.ke3, platform: platform)
                let payload = try finished.joiner.candidate(device: device, now: time)
                try device.pairingSend(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 3, payload: payload, platform: platform)
                pair = .joinTarget(deployment, id, device, reservation, finished.joiner)
            }
        case .joinTarget(let deployment, let id, let device, let reservation, let channel):
            if let payload = try device.pairingInbox(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 2, platform: platform) {
                let target = try channel.target(payload: payload, now: device.pairingSeconds(deployment: deployment, platform: platform))
                pair = .joinConfirm(deployment, id, device, reservation, channel, target)
                let approval = WorkspaceSyncEvent.joinApproval(try syncCandidateCode(candidate: device.candidate()))
                visiblePairApproval = approval
                emit(approval)
            }
        case .joinCommit(let deployment, let id, let device, let reservation):
            let now = try device.pairingSeconds(deployment: deployment, platform: platform)
            guard now < reservation.expires else { throw invalid("The pairing invitation expired.") }
            let action: SyncGroupAction
            do {
                action = try device.finishPairing(workspace: store, origin: deployment.origin, generation: deployment.generation,
                    operator: deployment.operator, rendezvous: id, platform: platform)
            } catch CoreError.Store(let message) where message == "Relay returned HTTP 403" || message == "Relay returned HTTP 404" {
                return
            }
            creator = false
            let preview = try preparePreview(action, choices: "{}")
            stopPairing()
            emit(.preview(preview))
        case .sponsorConfirm, .joinConfirm, nil:
            break
        }
    }

    private func recordAdmissionDates(_ devices: [SyncDeviceStatus]) {
        let namespace = SHA256.hash(data: Data(path.utf8)).prefix(16)
        for device in devices {
            let marker = "sync-admission-" + Self.rendezvousText(Data(namespace)) + "-"
                + Self.rendezvousText(device.id) + "-" + String(device.revision)
            let defaults = UserDefaults.standard
            let known = defaults.object(forKey: marker) as? Date
            let date = known ?? Date()
            if known == nil { defaults.set(date, forKey: marker) }
            status.firstVerified[device.id] = date
        }
    }

    private func requireMembershipWriter() throws {
        guard status.membershipAvailable, try store.syncCanChangeMembership() else {
            throw invalid("Membership changes require an active verified writer.")
        }
    }
}
