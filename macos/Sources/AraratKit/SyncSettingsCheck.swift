import CryptoKit
import Foundation

public enum SyncSettingsCheck {
    public static let argument = "--ararat-check=syncsettings"
    public static let invitationArgument = "--ararat-check=syncinvitation"

    private final class TestSlot: SyncPlatform, @unchecked Sendable {
        private let transport: SyncPlatformAdapter
        private let lock = NSLock()
        private var pins: Data?
        private(set) var allocationFailed = false
        private var loseChunkReceipt = false
        private var uncertainChunk: Data?

        init(path: String) {
            transport = SyncPlatformAdapter(path: path, userData: URL(fileURLWithPath: path).deletingLastPathComponent().appendingPathComponent("User Data"))
        }

        func allocateProfiles(count: UInt64, registered: [String], existing: [String]) throws -> [String] {
            do {
                return try transport.allocateProfiles(count: count, registered: registered, existing: existing)
            } catch {
                allocationFailed = true
                throw error
            }
        }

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
                    return SyncHttpResponse(retryAfter: nil, status: 429, body: Data())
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
        func removeLegacySync(backup: String?) -> Bool { true }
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
        let invitation = arguments.dropFirst().elementsEqual([invitationArgument])
        guard invitation || arguments.dropFirst().elementsEqual([argument]) else { return 2 }
        let name = invitation ? "syncinvitation" : "syncsettings"
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("syncsettings-" + UUID().uuidString)
        do {
            try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false,
                                                   attributes: [.posixPermissions: 0o700])
            defer { try? FileManager.default.removeItem(at: root) }
            if invitation {
                try runInvitation(root: root)
                print(#"{"check":"syncinvitation","ok":true,"profiles":3,"synthetic_pins":true}"#)
                return 0
            }
            try run(root: root)
            print(#"{"check":"syncsettings","ok":true,"profiles":2,"synthetic_pins":true}"#)
            return 0
        } catch CoreError.Store(let message), CoreError.Sync(let message, _) {
            FileHandle.standardError.write(Data((name + ": " + message + "\n").utf8))
            return 1
        } catch {
            FileHandle.standardError.write(Data((name + ": fixture failed\n").utf8))
            return 1
        }
    }

    private static let origin = "http://127.0.0.1:8787"
    private static let generation = Data(repeating: 43, count: 16)
    private static let operatorSeed = Data(repeating: 66, count: 32)

    private static func createGroup(profile: ProfileFixture) throws -> SyncGroupAction {
        let operatorKey = try Curve25519.Signing.PrivateKey(rawRepresentation: operatorSeed)
        let genesis = try profile.store.prepareSyncGenesis(origin: origin, generation: generation, backup: profile.backup, choices: "{}")
        let request = genesis.provisionRequest()
        var proof = Data([0x82])
        proof.append(request)
        proof.append(contentsOf: [0x58, 0x40])
        proof.append(try operatorKey.signature(for: request))
        return try genesis.confirmProvision(operatorKey: operatorKey.publicKey.rawRepresentation, proof: proof, platform: profile.slot)
    }

    private final class Answer<T>: @unchecked Sendable {
        var result: Result<T, Error>?
    }

    private final class Peer {
        let sync: WorkspaceSync
        private(set) var status = WorkspaceSyncStatus()
        private(set) var approval: String?

        init(_ fixture: ProfileFixture, credentials: TestCredentials = TestCredentials(), lifetime: Duration = .seconds(299)) {
            sync = WorkspaceSync(store: fixture.store, path: fixture.backup, platform: fixture.slot,
                                 slot: credentials, invitationLifetime: lifetime, installed: {})
            sync.start()
            DispatchQueue.main.async { [weak self] in
                self?.sync.observe { [weak self] event in
                    switch event {
                    case .status(let status): self?.status = status
                    case .sponsorApproval(let device), .joinApproval(let device): self?.approval = device
                    default: break
                    }
                }
            }
        }

        func call<T: Sendable>(_ action: @escaping @Sendable (WorkspaceSync) throws -> T) throws -> T {
            let answer = Answer<T>()
            sync.perform(action) { answer.result = $0 }
            try SyncSettingsCheck.wait("The sync queue did not answer.", seconds: 60) { answer.result != nil }
            return try answer.result!.get()
        }
    }

    private static func pump(seconds: TimeInterval) {
        let end = Date(timeIntervalSinceNow: seconds)
        while Date() < end { RunLoop.main.run(until: min(end, Date(timeIntervalSinceNow: 0.2))) }
    }

    private static func wait(_ failure: String, seconds: TimeInterval = 180, until done: () -> Bool) throws {
        let end = Date(timeIntervalSinceNow: seconds)
        while !done() {
            guard Date() < end else { throw CoreError.Store(message: failure) }
            pump(seconds: 0.2)
        }
    }

    private static func expect(_ value: Bool, _ failure: String) throws {
        guard value else { throw CoreError.Store(message: failure) }
    }

    private static func runInvitation(root: URL) throws {
        let notice = "The pairing invitation expired. If the other Mac showed an error, update Ararat on both Macs and create a new invitation."
        let pairingFailed = "Pairing failed. Check the code, and make sure both Macs have the latest version of Ararat. Then create a new invitation."
        let lifetime: TimeInterval = 60
        let first = try profile(root: root, name: "first")
        let group = try createGroup(profile: first)
        try install(group: group, profile: first, creator: true)
        let credentials = TestCredentials()
        try credentials.save(JSONEncoder().encode(WorkspaceSync.SavedGroup(
            credentials: group.credentialBytes(), backup: first.backup, creator: true)), as: .group)
        let deployment = group.deployment()
        let inviter = Peer(first, credentials: credentials, lifetime: .seconds(lifetime))
        let second = Peer(try profile(root: root, name: "second"))
        let third = Peer(try profile(root: root, name: "third"))
        try wait("The inviting workspace did not verify.") { inviter.status.membershipAvailable }

        let refused = try inviter.call { try $0.invite() }
        let wrongCode = refused.code == "00000000" ? "00000001" : "00000000"
        try second.call { try $0.joinPair(deployment: deployment, link: refused.link, code: wrongCode) }
        try wait("The joining workspace did not explain the failed pairing.") { second.status.error == pairingFailed }
        try expect(inviter.status.invitationNotice == nil, "The notice appeared before the invitation expired.")
        try wait("The inviting workspace did not report the expiry.") { inviter.status.invitationNotice == notice }
        let verified = inviter.status.lastVerified
        try wait("The inviting workspace stopped syncing after the expiry.") { inviter.status.lastVerified != verified }
        pump(seconds: 1)
        try expect(inviter.status.error == nil && inviter.status.invitationNotice == notice,
                   "A successful sync removed the expiry notice.")

        _ = try inviter.call { try $0.invite() }
        pump(seconds: 1)
        try expect(inviter.status.invitationNotice == nil, "A new invitation kept the old notice.")
        try inviter.call { try $0.cancelPairing() }
        pump(seconds: lifetime + 10)
        try expect(inviter.status.invitationNotice == nil, "A cancelled invitation was reported as expired.")

        _ = try inviter.call { try $0.invite() }
        try wait("The second expiry was not reported.") { inviter.status.invitationNotice == notice }
        let phrase = try group.recoveryPhrase()
        _ = try second.call { try $0.recoveryPreview(phrase: phrase, deployment: deployment) }
        _ = try second.call { try $0.confirmRecovery(lost: [], keep: [], cut: nil) }
        try wait("The inviting workspace did not see the recovered device.") { inviter.status.devices.count == 2 }
        try expect(inviter.status.invitationNotice == nil, "A joined device kept the expiry notice.")

        let used = try inviter.call { try $0.invite() }
        for code in [String(used.code.dropLast()), used.code + "0", "1234567a", "１２３４５６７８"] {
            do {
                try third.call { try $0.joinPair(deployment: deployment, link: used.link, code: code) }
                throw CoreError.Store(message: "A malformed pairing code was accepted.")
            } catch CoreError.Store("Invalid invitation or eight-digit code") {}
        }
        try third.call { try $0.joinPair(deployment: deployment, link: used.link, code: used.code) }
        try wait("The inviting workspace did not ask for approval.") { inviter.approval != nil }
        try inviter.call { try $0.approvePairing() }
        try wait("The joining workspace did not ask for approval.") { third.approval != nil }
        try expect(inviter.approval == third.approval, "The approvals name different devices.")
        try third.call { try $0.approvePairing() }
        try wait("The paired device was not admitted.") { inviter.status.devices.count == 3 }
        pump(seconds: lifetime + 10)
        try expect(inviter.status.invitationNotice == nil, "A used invitation was reported as expired.")
    }

    private static func run(root: URL) throws {
        let first = try profile(root: root, name: "first")
        let second = try profile(root: root, name: "second")
        guard !first.store.syncActive(), !second.store.syncActive() else {
            throw CoreError.Store(message: "A fresh profile synced before approval.")
        }

        _ = try first.store.createSpace(windowId: "window", name: "Shared check", spaceId: "sync-check-shared")
        _ = try second.store.createSpace(windowId: "window", name: "Second check", spaceId: "sync-check-second")
        let url = "https://second.test"
        let tab = try second.store.createTab(windowId: "window", url: url)
        guard let item = tab.selectedId else { throw CoreError.Store(message: "Missing local tab.") }
        let page = try second.store.liveOpen(windowId: "window", item: item, url: url)
        let sponsor = try createGroup(profile: first)
        let deployment = sponsor.deployment()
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
        try expect(second.store.takeSyncPageChanges().closed.isEmpty && second.store.liveTab(item: item) == page.id,
                   "Initial approval closed a page in the paired profile.")
        let names = Set(second.store.snapshot(windowId: "window").spaces.map(\.title))
        guard names.isSuperset(of: ["Shared check", "Second check"]),
              let left = try first.slot.pinRead(), let right = try second.slot.pinRead(), left != right else {
            throw CoreError.Store(message: "The independently anchored additive preview did not install.")
        }

        let leftCredentials = try sponsor.credentialBytes()
        let rightCredentials = try joined.credentialBytes()
        Thread.sleep(forTimeInterval: 61)
        let directory = SyncProfileDirectory.newName()
        try FileManager.default.createDirectory(at: root.appendingPathComponent("first/User Data/" + directory), withIntermediateDirectories: false)
        try first.store.registerRegularProfiles(directories: [directory])
        _ = try first.store.createSpaceInProfile(windowId: "window", name: "Retry check", spaceId: "retry", directory: directory)
        for _ in 0..<2 {
            _ = try runCredentialSync(workspace: first.store, bytes: leftCredentials, platform: first.slot, send: true)
        }
        let folders = root.appendingPathComponent("second/User Data")
        let moved = root.appendingPathComponent("second/moved")
        try FileManager.default.moveItem(at: folders, to: moved)
        let receiver = WorkspaceSync(store: second.store, path: second.backup, platform: second.slot,
                                     slot: credentialSlot, installed: {})
        func received() -> Bool { second.store.snapshot(windowId: "window").spaces.contains { $0.id == "retry" } }
        receiver.retry()
        try expect(second.slot.allocationFailed && !received(), "Expected a failed allocation before Retry.")
        try FileManager.default.moveItem(at: moved, to: folders)
        receiver.retry()
        try expect(received(), "Retry did not receive the new space.")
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
        _ = try runCredentialSync(workspace: second.store, bytes: rightCredentials, platform: second.slot, send: true)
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
        let recovery = try startSyncRecovery(saved: nil, phrase: reenrolled.recoveryPhrase(), origin: origin,
            generation: generation, operator: deployment.operator, platform: unpinnedSlot)
        var streams = try recovery.recoveryStreams(platform: unpinnedSlot)
        for index in streams.indices { streams[index].keepThrough = 0 }
        let cut = try recovery.verifyRecoveryCut(workspace: unpinned, streams: streams, resetClock: true, platform: unpinnedSlot)
        let recoveryStage = root.appendingPathComponent("recovery-rotation").path
        let recoveryJob = try recovery.beginRecoveryUpload(
            workspace: unpinned,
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
            let conflicts = (value?["questions"] as? [[String: Any]])?.compactMap { $0["field"] as? String } ?? []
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
