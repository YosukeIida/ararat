import CryptoKit
import Foundation

public enum SyncSettingsCheck {
    public static let argument = "--ararat-check=syncsettings"

    private final class TestSlot: SyncPlatform, @unchecked Sendable {
        private let transport: SyncPlatformAdapter
        private let lock = NSLock()
        private var pins: Data?

        init(path: String) { transport = SyncPlatformAdapter(path: path) }

        func clock() -> SyncClockReading? { transport.clock() }
        func request(request: SyncHttpRequest) throws -> SyncHttpResponse { try transport.request(request: request) }
        func pinRead() throws -> Data? { lock.withLock { pins } }
        func pinAdvance(expected: Data?, next: Data) throws {
            try lock.withLock {
                guard pins == expected else { throw CoreError.Store(message: "Test pin mismatch.") }
                pins = next
            }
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
        try candidate.pairingSend(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 4, payload: admission, platform: second.slot)
        let admitted = try required(sponsor.pairingInbox(rendezvous: id, ordinal: 4, platform: first.slot))
        _ = try channel.admit(payload: admitted, group: sponsor, platform: first.slot)
        let joined = try candidate.finishPairing(workspace: second.store, origin: origin, generation: generation,
                                                operator: deployment.operator, rendezvous: id, platform: second.slot)
        try second.store.initialSyncBackup(path: second.backup)
        try install(group: joined, profile: second, creator: false)
        let names = Set(second.store.snapshot(windowId: "window").spaces.map(\.title))
        guard names.isSuperset(of: ["Shared check", "Second check"]),
              let left = try first.slot.pinRead(), let right = try second.slot.pinRead(), left != right else {
            throw CoreError.Store(message: "The independently anchored additive preview did not install.")
        }

        let leftCredentials = try sponsor.credentialBytes()
        let rightCredentials = try joined.credentialBytes()
        Thread.sleep(forTimeInterval: 61)
        let latest = try restoreSyncGroup(bytes: leftCredentials, platform: first.slot)
        let oldPhrase = try latest.recoveryPhrase()
        try latest.rotatePhrase(workspace: first.store, lost: [], keep: [], platform: first.slot)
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
        try second.slot.pinAdvance(expected: second.slot.pinRead(), next: Data())
        guard try !second.store.syncCanChangeMembership() else {
            throw CoreError.Store(message: "A profile with a fenced writer can change membership.")
        }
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
        for _ in 0..<12 {
            switch try group.initialStep(workspace: profile.store, lease: lease, window: "window", platform: profile.slot) {
            case .installed: return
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
