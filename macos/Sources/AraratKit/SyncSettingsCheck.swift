import CryptoKit
import Foundation

public enum SyncSettingsCheck {
    public static let argument = "--ararat-check=syncsettings"

    private final class TestSlot: SyncPlatform, @unchecked Sendable {
        private let transport: SyncPlatformAdapter
        private let lock = NSLock()
        private var pins: Data?
        private var loseChunkReceipt = false
        private var uncertainChunk: Data?

        init(path: String) { transport = SyncPlatformAdapter(path: path) }

        func clock() -> SyncClockReading? { transport.clock() }
        func request(request: SyncHttpRequest) throws -> SyncHttpResponse {
            let response = try transport.request(request: request)
            if response.status >= 400 {
                let route = ["bootstrap", "exclusive-lease", "membership", "snapshot-stage", "prepare", "devices", "blobs"]
                    .last { request.url.contains("/" + $0) } ?? "sync"
                FileHandle.standardError.write(Data(("syncsettings relay " + route + " HTTP \(response.status)\n").utf8))
            }
            guard request.method == "PUT", request.url.contains("/snapshot-stage/"), response.status == 200 else { return response }
            return try lock.withLock {
                if loseChunkReceipt {
                    loseChunkReceipt = false
                    uncertainChunk = request.body
                    return SyncHttpResponse(status: 429, body: Data())
                }
                if let uncertainChunk {
                    guard uncertainChunk == request.body else {
                        throw CoreError.Store(message: "A retried chunk changed its ciphertext.")
                    }
                    self.uncertainChunk = nil
                }
                return response
            }
        }
        func loseNextChunkReceipt() { lock.withLock { loseChunkReceipt = true } }
        func pinRead() throws -> Data? { lock.withLock { pins } }
        func pinAdvance(expected: Data?, next: Data) throws {
            try lock.withLock {
                guard pins == expected else { throw CoreError.Store(message: "Test pin mismatch.") }
                pins = next
            }
        }
    }

    private final class TestCredentials: SyncCredentialSlot {
        private let lock = NSLock()
        private var values: [SyncCredentialItem: Data] = [:]
        let completedPair = DispatchSemaphore(value: 0)

        func contains(_ item: SyncCredentialItem) -> Bool { lock.withLock { values[item] != nil } }
        func read(_ item: SyncCredentialItem) throws -> Data? { lock.withLock { values[item] } }
        func save(_ data: Data, as item: SyncCredentialItem) throws { lock.withLock { values[item] = data } }
        func remove(_ item: SyncCredentialItem) throws {
            lock.withLock { values[item] = nil }
            if item == .pairing { completedPair.signal() }
        }
    }

    public static func main(arguments: [String]) -> Int32 {
        guard arguments.dropFirst().elementsEqual([argument]) else { return 2 }
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("syncsettings-" + UUID().uuidString)
        do {
            try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false,
                                                   attributes: [.posixPermissions: 0o700])
            defer { try? FileManager.default.removeItem(at: root) }
            try run(root: root)
            print(#"{"check":"syncsettings","ok":true,"profiles":2,"synthetic_pins":true}"#)
            return 0
        } catch CoreError.Store(let message) {
            FileHandle.standardError.write(Data(("syncsettings: " + message + "\n").utf8))
            return 1
        } catch {
            FileHandle.standardError.write(Data("syncsettings: fixture failed\n".utf8))
            return 1
        }
    }

    private static func run(root: URL) throws {
        let origin = "http://127.0.0.1:8787"
        let generation = Data(repeating: 43, count: 16)
        let operatorKey = try Curve25519.Signing.PrivateKey(rawRepresentation: Data(repeating: 66, count: 32))
        let deployment = SyncDeployment(origin: origin, generation: generation, operator: operatorKey.publicKey.rawRepresentation)
        let first = try profile(root: root, name: "first")
        let second = try profile(root: root, name: "second")
        guard !first.store.syncActive(), !second.store.syncActive() else {
            throw CoreError.Store(message: "A fresh profile synced before approval.")
        }

        _ = try first.store.createSpace(windowId: "window", name: "Shared check", spaceId: "sync-check-shared")
        _ = try second.store.createSpace(windowId: "window", name: "Second check", spaceId: "sync-check-second")
        let genesis = try first.store.prepareSyncGenesis(origin: origin, generation: generation, backup: first.backup, choices: "{}")
        let request = genesis.provisionRequest()
        var proof = Data([0x82])
        proof.append(request)
        proof.append(contentsOf: [0x58, 0x40])
        proof.append(try operatorKey.signature(for: request))
        let sponsor = try genesis.confirmProvision(operatorKey: deployment.operator, proof: proof, platform: first.slot)
        try install(group: sponsor, profile: first, creator: true)
        Thread.sleep(forTimeInterval: 61)

        let invitation = try sponsor.createInvitation(platform: first.slot)
        let candidate = try SyncDeviceAction.generate()
        let id = invitation.rendezvous
        let reservation = try candidate.reserveInvitation(deployment: deployment, rendezvous: id, platform: second.slot)
        let started = try startSyncPairing(rendezvous: id, code: invitation.code, expires: reservation.expires, now: reservation.now)
        let timestamp = reservation.now
        try candidate.sendPairingStart(deployment: deployment, rendezvous: id, slot: reservation.slot, ke1: started.ke1, platform: second.slot)
        let firstMessage = try required(sponsor.pairingInbox(rendezvous: id, ordinal: 1, platform: first.slot))
        let secondMessage = try invitation.sponsor.startReserved(payload: firstMessage, now: timestamp)
        try sponsor.pairingSend(rendezvous: id, ordinal: 1, payload: secondMessage, platform: first.slot)
        let reply = try required(candidate.pairingInbox(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 1, platform: second.slot))
        let finished = try started.joiner.finish(ke2: reply, now: timestamp)
        try candidate.pairingSend(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 2, payload: finished.ke3, platform: second.slot)
        let proofOfCode = try required(sponsor.pairingInbox(rendezvous: id, ordinal: 2, platform: first.slot))
        let channel = try invitation.sponsor.finish(ke3: proofOfCode, now: timestamp)
        let payload = try finished.joiner.candidate(device: candidate, now: timestamp)
        try candidate.pairingSend(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 3, payload: payload, platform: second.slot)
        let incoming = try required(sponsor.pairingInbox(rendezvous: id, ordinal: 3, platform: first.slot))
        let verified = try channel.candidate(payload: incoming, now: timestamp)
        let confirmed = try channel.confirm(candidate: verified, group: sponsor, now: timestamp)
        try sponsor.pairingSend(rendezvous: id, ordinal: 2, payload: confirmed, platform: first.slot)
        let confirmation = try required(candidate.pairingInbox(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 2, platform: second.slot))
        let target = try finished.joiner.target(payload: confirmation, now: timestamp)
        let admission = try finished.joiner.confirm(workspace: second.store, device: candidate, target: target, now: timestamp)
        try second.store.initialSyncBackup(path: second.backup)
        let savedPair = try WorkspaceSync.approvedPair(deployment: deployment, rendezvous: id, device: candidate,
            reservation: reservation, message: admission, backup: second.backup)
        try candidate.pairingSend(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 4, payload: admission, platform: second.slot)
        let admitted = try required(sponsor.pairingInbox(rendezvous: id, ordinal: 4, platform: first.slot))
        _ = try channel.admit(payload: admitted, group: sponsor, platform: first.slot)
        let credentialSlot = TestCredentials()
        try credentialSlot.save(savedPair, as: .pairing)
        let storedPair: WorkspaceSync.SavedGroup
        do {
            let restarted = WorkspaceSync(store: second.store, path: second.backup, platform: second.slot,
                                          slot: credentialSlot, installed: {})
            restarted.start()
            storedPair = try withExtendedLifetime(restarted) {
                guard credentialSlot.completedPair.wait(timeout: .now() + 45) == .success,
                      let keys = try credentialSlot.read(.group) else {
                    throw CoreError.Store(message: "The restarted workspace did not finish its approved pairing.")
                }
                return try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: keys)
            }
        }
        let joined = try restoreSyncGroup(bytes: storedPair.credentials, platform: second.slot)
        try install(group: joined, profile: second, creator: false)
        let names = Set(second.store.snapshot(windowId: "window").spaces.map(\.title))
        guard names.isSuperset(of: ["Shared check", "Second check"]),
              let left = try first.slot.pinRead(), let right = try second.slot.pinRead(), left != right else {
            throw CoreError.Store(message: "The independently anchored additive preview did not install.")
        }

        let leftCredentials = try sponsor.credentialBytes()
        let rightCredentials = try joined.credentialBytes()
        let lower = root.appendingPathComponent("lower.sqlite").path
        try second.store.initialSyncBackup(path: lower)
        let unpinnedCopy = root.appendingPathComponent("unpinned.sqlite").path
        try first.store.initialSyncBackup(path: unpinnedCopy)
        Thread.sleep(forTimeInterval: 61)
        let latest = try restoreSyncGroup(bytes: leftCredentials, platform: first.slot)
        let oldPhrase = try latest.recoveryPhrase()
        let stage = root.appendingPathComponent("rotation").path
        let job = try latest.beginRotationUpload(workspace: first.store, lost: [], keep: [], directory: stage, platform: first.slot)
        first.slot.loseNextChunkReceipt()
        do {
            _ = try advanceSyncRotation(bytes: job, directory: stage, platform: first.slot)
            throw CoreError.Store(message: "Missing simulated rotation receipt failure.")
        } catch CoreError.Store(let message) where message == "Relay returned HTTP 429" {}
        _ = try finishRotation(job, directory: stage, platform: first.slot)
        let rotated = try restoreSyncGroup(bytes: leftCredentials, platform: first.slot)
        guard rotated.epochNumber() == 2, try rotated.recoveryPhrase() != oldPhrase,
              try rotated.deviceStatus(platform: first.slot).allSatisfy({ $0.ackExpected && !$0.acknowledged }) else {
            throw CoreError.Store(message: "Rotation did not commit separately from survivor acknowledgments.")
        }
        _ = try runCredentialSync(workspace: second.store, window: "window", bytes: rightCredentials, platform: second.slot)
        let survivor = try restoreSyncGroup(bytes: rightCredentials, platform: second.slot)
        try survivor.ackEpoch(platform: second.slot)
        guard try rotated.deviceStatus(platform: first.slot).filter(\.acknowledged).count == 1 else {
            throw CoreError.Store(message: "The survivor acknowledgment did not verify.")
        }
        let checkpointLease = try survivor.initialAcquire(platform: second.slot)
        try survivor.initialCheckpoint(workspace: second.store, lease: checkpointLease, platform: second.slot)
        try survivor.initialRelease(lease: checkpointLease, platform: second.slot)
        Thread.sleep(forTimeInterval: 61)
        let restored = try WorkspaceStore.openPinnedBrowser(path: lower, enableInitialShortcut: false, platform: second.slot)
        guard try restored.syncRestoredWriter()?.pinsSurvived == true, try !restored.syncCanChangeMembership() else {
            throw CoreError.Store(message: "The lower restored copy is not fenced by its independent pins.")
        }
        _ = try restored.createSpace(windowId: "window", name: "Restored local space", spaceId: "restored-local")
        let restoredBackup = root.appendingPathComponent("restored-backup.sqlite").path
        try restored.initialSyncBackup(path: restoredBackup)
        let prior = try survivor.credentialBytes()
        let review = try prepareSyncReplacement(workspace: restored, credentials: prior, platform: second.slot)
        let replacement = try replaceSyncWriter(workspace: restored, credentials: prior, review: review, platform: second.slot)
        let repeated = try replaceSyncWriter(workspace: restored, credentials: prior, review: review, platform: second.slot)
        guard try replacement.credentialBytes() == repeated.credentialBytes() else {
            throw CoreError.Store(message: "The committed replacement did not survive retry.")
        }
        let reenrollment = SyncEnrollmentPreview(backup: restoredBackup, choices: "{}", priorCredentials: prior)
        let preview = try replacement.reenrollmentPreview(workspace: restored, review: reenrollment, platform: second.slot)
        guard preview.readiness, try restored.syncRestoredWriter() != nil else {
            throw CoreError.Store(message: "The restored copy changed before preview approval.")
        }
        let lease = try replacement.initialAcquire(platform: second.slot)
        try replacement.beginReenrollment(workspace: restored, lease: lease, review: reenrollment,
                                          approval: preview.approval, platform: second.slot)
        try completePublication(group: replacement, profile: .init(store: restored, slot: second.slot, backup: restoredBackup), lease: lease)
        let restoredNames = Set(restored.snapshot(windowId: "window").spaces.map(\.title))
        guard restoredNames.isSuperset(of: ["Shared check", "Second check", "Restored local space"]),
              try restored.syncRestoredWriter() == nil else {
            throw CoreError.Store(message: "The restored copy did not install its additive union.")
        }
        Thread.sleep(forTimeInterval: 61)
        let unpinnedSlot = TestSlot(path: unpinnedCopy)
        let unpinned = try WorkspaceStore.openPinnedBrowser(path: unpinnedCopy, enableInitialShortcut: false, platform: unpinnedSlot)
        guard try unpinned.syncRestoredWriter()?.pinsSurvived == false else {
            throw CoreError.Store(message: "Fresh recovery did not disclose missing independent pins.")
        }
        let unpinnedBackup = root.appendingPathComponent("unpinned-backup.sqlite").path
        try unpinned.initialSyncBackup(path: unpinnedBackup)
        let fresh = try prepareSyncReplacement(workspace: unpinned, credentials: leftCredentials, platform: unpinnedSlot)
        let reenrolled = try replaceSyncWriter(workspace: unpinned, credentials: leftCredentials, review: fresh, platform: unpinnedSlot)
        let unpinnedReview = SyncEnrollmentPreview(backup: unpinnedBackup, choices: "{}", priorCredentials: nil)
        let unpinnedPreview = try reenrolled.reenrollmentPreview(workspace: unpinned, review: unpinnedReview, platform: unpinnedSlot)
        guard unpinnedPreview.readiness, try unpinnedSlot.pinRead() == nil else {
            throw CoreError.Store(message: "Missing-pin recovery installed a writer before approval.")
        }
        let unpinnedLease = try reenrolled.initialAcquire(platform: unpinnedSlot)
        try reenrolled.beginReenrollment(workspace: unpinned, lease: unpinnedLease, review: unpinnedReview,
                                        approval: unpinnedPreview.approval, platform: unpinnedSlot)
        try completePublication(group: reenrolled, profile: .init(store: unpinned, slot: unpinnedSlot, backup: unpinnedBackup),
                                lease: unpinnedLease)
        guard try unpinnedSlot.pinRead() != nil, try unpinned.syncRestoredWriter() == nil else {
            throw CoreError.Store(message: "Fresh recovery did not install its new anchor.")
        }

        Thread.sleep(forTimeInterval: 61)
        let recovery = try SyncDeviceAction.generate().startRecovery(phrase: reenrolled.recoveryPhrase(), origin: origin,
            generation: generation, operator: deployment.operator, platform: unpinnedSlot)
        var streams = try recovery.recoveryStreams(platform: unpinnedSlot)
        for index in streams.indices { streams[index].keepThrough = 0 }
        let cut = try recovery.verifyRecoveryCut(streams: streams, resetClock: true, platform: unpinnedSlot)
        let recoveryStage = root.appendingPathComponent("recovery-rotation").path
        let recoveryJob = try recovery.beginRecoveryUpload(
            selection: SyncRecoverySelection(lost: [review.newDevice], keep: [], cutoffCbor: cut.cutoff,
                                             resetMillis: cut.resetMillis, frozenCbor: cut.frozen),
            directory: recoveryStage, platform: unpinnedSlot)
        let recoveredBytes = try finishRotation(recoveryJob, directory: recoveryStage, platform: unpinnedSlot)
        let recovered = try restoreSyncGroup(bytes: recoveredBytes, platform: unpinnedSlot)
        guard recovered.epochNumber() == 3, cut.resetMillis != nil, !cut.streams.isEmpty else {
            throw CoreError.Store(message: "The reviewed recovery cut and clock reset did not commit.")
        }
    }

    private static func finishRotation(_ saved: Data, directory: String, platform: TestSlot) throws -> Data {
        var job = saved
        for _ in 0..<12 {
            switch try advanceSyncRotation(bytes: job, directory: directory, platform: platform) {
            case .progress(let next, _, _): job = next
            case .finished(let credentials): return credentials
            case .expired: throw CoreError.Store(message: "The fixture rotation expired.")
            }
        }
        throw CoreError.Store(message: "The fixture rotation did not finish.")
    }

    private struct ProfileFixture {
        let store: WorkspaceStore
        let slot: TestSlot
        let backup: String
    }

    private static func profile(root: URL, name: String) throws -> ProfileFixture {
        let profile = root.appendingPathComponent(name)
        try FileManager.default.createDirectory(at: profile.appendingPathComponent("User Data"), withIntermediateDirectories: true)
        let path = profile.appendingPathComponent("workspace.sqlite").path
        let slot = TestSlot(path: path)
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
        return ProfileFixture(store: store, slot: slot, backup: profile.appendingPathComponent("before.sqlite").path)
    }

    private static func install(group: SyncGroupAction, profile: ProfileFixture, creator: Bool) throws {
        var choices = "{}"
        var preview = try group.initialPreview(workspace: profile.store, backup: profile.backup, choices: choices, platform: profile.slot)
        if !creator && !preview.readiness {
            let value = try JSONSerialization.jsonObject(with: Data(preview.previewJson.utf8)) as? [String: Any]
            let options = value?["mapping_options"] as? [String: [String: [[String: String]]]]
            if let local = options?["local"]?["profiles"]?.first?["id"],
               let shared = options?["shared"]?["profiles"]?.first?["id"] {
                let data = try JSONSerialization.data(withJSONObject: ["profiles": [local: shared]])
                choices = String(decoding: data, as: UTF8.self)
                preview = try group.initialPreview(workspace: profile.store, backup: profile.backup, choices: choices, platform: profile.slot)
            }
        }
        guard preview.readiness else {
            let value = try JSONSerialization.jsonObject(with: Data(preview.previewJson.utf8)) as? [String: Any]
            let conflicts = (value?["conflicts"] as? [[String: Any]])?.compactMap { $0["field"] as? String } ?? []
            throw CoreError.Store(message: "Fixture preview needs choices: " + conflicts.joined(separator: ", "))
        }
        let lease = try group.initialAcquire(platform: profile.slot)
        try group.initialBegin(workspace: profile.store, lease: lease,
            approved: SyncInitialApproval(backup: profile.backup, approval: preview.approval, choices: choices, creator: creator),
            platform: profile.slot)
        try completePublication(group: group, profile: profile, lease: lease)
    }

    private static func completePublication(group: SyncGroupAction, profile: ProfileFixture, lease: SyncLeaseAction) throws {
        for _ in 0..<12 {
            switch try group.initialStep(workspace: profile.store, lease: lease, window: "window", platform: profile.slot) {
            case .installed:
                do {
                    try group.initialRelease(lease: lease, platform: profile.slot)
                } catch CoreError.Store(let message) where message == "Relay returned HTTP 429" {
                    Thread.sleep(forTimeInterval: 61)
                    try group.initialRelease(lease: lease, platform: profile.slot)
                }
                return
            case .sent: continue
            case .needsLease, .needsApproval: throw CoreError.Store(message: "Fixture initial publication changed.")
            }
        }
        throw CoreError.Store(message: "Fixture initial publication did not finish.")
    }

    private static func required(_ data: Data?) throws -> Data {
        guard let data else { throw CoreError.Store(message: "Pairing message missing from local relay.") }
        return data
    }
}
