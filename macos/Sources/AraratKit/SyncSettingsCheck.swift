import CryptoKit
import Foundation

public enum SyncSettingsCheck {
    public static let argument = "--ararat-check=syncsettings"
    public static let invitationArgument = "--ararat-check=syncinvitation"

    private final class TestSlot: SyncPinsSlot, @unchecked Sendable {
        let credentials = TestCredentials()
        func recoveryRead() throws -> Data? { try credentials.recoveryRead() }
        func recoverySave(expected: Data?, next: Data) throws { try credentials.recoverySave(expected: expected, next: next) }
        func recoveryInstall(expected: Data, credentials: Data, backup: String) throws {
            try self.credentials.recoveryInstall(expected: expected, credentials: credentials, backup: backup)
        }
        func recoveryClear(expected: Data) throws { try credentials.recoveryClear(expected: expected) }
        private let transport: SyncPlatformAdapter
        private let name: String
        private let lock = NSLock()
        private var pins: Data?
        var offline = false
        var missingOnce: String?
        private var limitNext = false
        private var limitedAt: ContinuousClock.Instant?
        private(set) var retryDelay: Duration?

        func limitNextRequest() { limitNext = true }
        private(set) var allocationFailed = false

        init(path: String, name: String) {
            self.name = name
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

        private let samples = SyncRelayClock()
        func relayClock() -> SyncRelayClock { samples }
        func clock() -> SyncClockReading? { transport.clock() }
        func request(request: SyncHttpRequest) throws -> SyncHttpResponse {
            guard request.url.hasPrefix(origin + "/v2/") || request.url == origin + "/v1/time" else {
                throw CoreError.Store(message: "Unexpected sync endpoint.")
            }
            if offline { throw CoreError.Store(message: "Offline") }
            if let path = missingOnce, request.url.contains(path) {
                missingOnce = nil
                return SyncHttpResponse(retryAfter: nil, status: 404, body: Data())
            }
            if limitNext {
                limitNext = false
                limitedAt = .now
                return SyncHttpResponse(retryAfter: 60, status: 429, body: Data())
            }
            if let limitedAt {
                retryDelay = limitedAt.duration(to: .now)
                self.limitedAt = nil
            }
            let response = try transport.request(request: request)
            let route = ["time", "groups", "ack", "limits", "release", "pair", "devices", "page", "slot", "commit", "membership", "bootstrap"]
                .last { request.url.contains("/" + $0) } ?? "sync"
            FileHandle.standardError.write(Data(("syncsettings relay " + route + " HTTP \(response.status) at \(Date().timeIntervalSince1970) \(name)\n").utf8))
            return response
        }
        func removeLegacySync(backup: String?) -> Bool { true }
        func pinRead() throws -> Data? { lock.withLock { pins } }
        func removePins() throws { lock.withLock { pins = nil } }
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
        private var limitPreview: TestSlot?
        func limitNextPreview(_ slot: TestSlot) { lock.withLock { limitPreview = slot } }
        func save(_ data: Data, as item: SyncCredentialItem) throws {
            lock.withLock {
                values[item] = data
                if item == .group {
                    limitPreview?.limitNextRequest()
                    limitPreview = nil
                }
            }
        }
        func remove(_ item: SyncCredentialItem) throws {
            lock.withLock { values[item] = nil }
            if item == .pairing { completedPair.signal() }
        }
    }

    public static func main(arguments: [String], checkCard: (WorkspaceSync) throws -> Void) -> Int32 {
        let invitation = arguments.dropFirst().elementsEqual([invitationArgument])
        guard invitation || arguments.dropFirst().elementsEqual([argument]) else { return 2 }
        let name = invitation ? "syncinvitation" : "syncsettings"
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("syncsettings-" + UUID().uuidString)
        do {
            try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false,
                                                   attributes: [.posixPermissions: 0o700])
            defer { try? FileManager.default.removeItem(at: root) }
            if invitation {
                try runInvitation(root: root, checkCard: checkCard)
                print(#"{"check":"syncinvitation","ok":true,"profiles":3,"synthetic_pins":true}"#)
                return 0
            }
            try run(root: root, checkCard: checkCard)
            print(#"{"check":"syncsettings","ok":true,"profiles":4,"synthetic_pins":true}"#)
            return 0
        } catch CoreError.Store(let message), CoreError.Sync(let message, _) {
            FileHandle.standardError.write(Data((name + ": " + message + "\n").utf8))
            return 1
        } catch {
            FileHandle.standardError.write(Data((name + ": fixture failed\n").utf8))
            return 1
        }
    }

    private static let port = ProcessInfo.processInfo.environment["ARARAT_SYNC_TEST_PORT"].flatMap(UInt16.init) ?? 8787
    private static let origin = "http://127.0.0.1:\(port)"
    private static let generation = Data(repeating: 43, count: 16)
    private static let operatorSeed = Data(repeating: 66, count: 32)

    private static func createGroup(profile: ProfileFixture) throws -> SyncGroupAction {
        let operatorKey = try Curve25519.Signing.PrivateKey(rawRepresentation: operatorSeed)
        let genesis = try profile.store.prepareReplicaGenesis(origin: origin, generation: generation, backup: profile.backup, choices: "{}")
        let request = genesis.provisionRequest()
        var proof = Data([0x82])
        proof.append(request)
        proof.append(contentsOf: [0x58, 0x40])
        proof.append(try operatorKey.signature(for: request))
        return try genesis.confirmReplicaProvision(operatorKey: operatorKey.publicKey.rawRepresentation, proof: proof, platform: profile.slot)
    }

    private final class Answer<T>: @unchecked Sendable {
        var result: Result<T, Error>?
    }

    private final class Peer {
        let sync: WorkspaceSync
        private(set) var status = WorkspaceSyncStatus()
        var approval: String?
        var preview: String?

        init(_ fixture: ProfileFixture, credentials: TestCredentials = TestCredentials(), lifetime: Duration = .seconds(299)) {
            sync = WorkspaceSync(store: fixture.store, path: fixture.backup, platform: fixture.slot,
                                 slot: credentials, invitationLifetime: lifetime, installed: {})
            sync.changeActivity(true, wake: false)
            sync.start()
            DispatchQueue.main.async { [weak self] in
                self?.sync.observe { [weak self] event in
                    switch event {
                    case .status(let status): self?.status = status
                    case .preview(let value, _, _): self?.preview = value.previewJson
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

    private static func runInvitation(root: URL, checkCard: (WorkspaceSync) throws -> Void) throws {
        let notice = "The pairing invitation expired. If the other Mac showed an error, update Ararat on both Macs and create a new invitation."
        let pairingFailed = "Pairing failed. Check the code, and make sure both Macs have the latest version of Ararat. Then create a new invitation."
        let lifetime: TimeInterval = 60
        let first = try profile(root: root, name: "first")
        let group = try createGroup(profile: first)
        try install(group: group, profile: first, creator: true)
        let credentials = TestCredentials()
        try credentials.save(JSONEncoder().encode(WorkspaceSync.SavedGroup(
            credentials: group.credentialBytes(), backup: first.backup, creator: true, replica: true)), as: .group)
        let deployment = group.deployment()
        let inviter = Peer(first, credentials: credentials, lifetime: .seconds(lifetime))
        let second = Peer(try profile(root: root, name: "second"))
        let local = try profile(root: root, name: "third")
        _ = try local.store.createSpace(windowId: "window", name: "Keep", spaceId: "keep")
        let tab = try local.store.createTab(windowId: "window", url: "https://keep.test")
        guard let archived = tab.selectedId else { throw CoreError.Store(message: "Missing tab.") }
        _ = try local.store.archiveItem(windowId: "window", id: archived)
        _ = try local.store.createTab(windowId: "window", url: "https://open.test")
        let pending = TestCredentials()
        let third = Peer(local, credentials: pending)
        try wait("The inviting workspace did not verify.") { inviter.status.membershipAvailable }

        do {
            _ = try third.call { try $0.invite() }
            throw CoreError.Store(message: "An unverified workspace issued an invitation.")
        } catch CoreError.Store("Membership changes require an active verified writer.") {}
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
        let interrupted = try inviter.call { try $0.invite() }
        try third.call { try $0.joinPair(deployment: deployment, link: interrupted.link, code: interrupted.code) }
        try wait("Missing sponsor approval before interruption.") { inviter.approval != nil }
        try inviter.call { try $0.approvePairing() }
        try wait("Missing joiner approval before interruption.") { third.approval != nil }
        try third.call { sync in
            try sync.approvePairing()
            local.slot.offline = true
            defer { local.slot.offline = false }
            sync.retry()
        }
        try expect(third.status.error == "Relay request failed", "Missing connection failure after approval.")
        try inviter.call { sync in
            first.slot.offline = true
            defer { first.slot.offline = false }
            sync.tick(force: true)
        }
        try expect(inviter.status.invitationNotice != nil, "The sponsor did not report the interruption.")
        try wait("The connection error survived a successful proof resend.") {
            third.status.resumingPairing && third.status.error == nil && !third.status.receiving
        }
        try expect(!third.status.canRetry && !third.status.setupAvailable, "An unconfirmed admission offered a retry or preview.")
        try third.call { sync in
            local.slot.missingOnce = "/v2/pair/"
            sync.retry()
        }
        try expect(third.status.error?.contains("Cancel Pairing") == true && !third.status.canRetry,
                   "The missing invitation did not explain how to start again.")
        try checkCard(third.sync)
        try third.call { try $0.cancelPairing() }
        try expect(!pending.hasSaved(.pairing) && third.status.error == nil, "Cancellation kept the interrupted pairing.")
        inviter.approval = nil
        third.approval = nil
        try wait("The sponsor could not invite again.") { inviter.status.membershipAvailable }
        let used = try inviter.call { try $0.invite() }
        for code in [String(used.code.dropLast()), used.code + "0", "1234567a", "１２３４５６７８"] {
            do {
                try third.call { try $0.joinPair(deployment: deployment, link: used.link, code: code) }
                throw CoreError.Store(message: "A malformed pairing code was accepted.")
            } catch CoreError.Store("Invalid invitation or eight-digit code") {}
        }
        try third.call { try $0.joinPair(deployment: deployment, link: used.link, code: used.code) }
        try wait("The inviting workspace did not ask for approval.") { inviter.approval != nil }
        let candidate = inviter.approval
        try inviter.call { sync in
            _ = try first.store.createSpace(windowId: "window", name: "During approval", spaceId: "during-approval")
            sync.tick(force: true, edited: true)
            try sync.approvePairing()
        }
        try expect(inviter.status.approvalNotice != nil && inviter.status.error == nil, "The queued edit closed the invitation.")
        try wait("The queued edit did not sync.") { inviter.status.membershipAvailable }
        try expect(inviter.status.approvalNotice == nil && inviter.approval == candidate && third.approval == nil,
                   "Syncing the edit sent or discarded the approval.")
        try inviter.call { try $0.approvePairing() }
        try wait("The joining workspace did not ask for approval.") { third.approval != nil }
        try expect(inviter.approval == third.approval, "The approvals name different devices.")
        try third.call { try $0.approvePairing() }
        try wait("The paired device was not admitted.") { inviter.status.devices.count == 2 && third.status.setupAvailable }
        try wait("Missing first automatic preview.") { third.preview != nil }
        try checkCard(third.sync)
        let firstKey = third.approval
        try expect(third.status.resumingPairing, "Cancel Pairing disappeared after admission.")
        let before = local.store.snapshot(windowId: "window")
        let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: required(pending.read(.group)))
        try third.call { try $0.cancelPairing() }
        try expect(!pending.activated && !pending.hasSaved(.pairing), "Cancelled credentials survived.")
        try expect(FileManager.default.fileExists(atPath: saved.backup), "Cancellation removed the backup.")
        let after = local.store.snapshot(windowId: "window")
        try expect(after == before, "Cancellation changed local data.")
        inviter.approval = nil
        third.approval = nil
        third.preview = nil
        pending.limitNextPreview(local.slot)
        FileHandle.standardError.write(Data("syncinvitation reinvite\n".utf8))
        let retry = try inviter.call { try $0.invite() }
        try third.call { try $0.joinPair(deployment: deployment, link: retry.link, code: retry.code) }
        try wait("Missing sponsor retry approval.") { inviter.approval != nil }
        let retryCandidate = inviter.approval
        try inviter.call { sync in
            first.slot.offline = true
            defer { first.slot.offline = false }
            sync.tick(force: true)
            try sync.approvePairing()
        }
        try expect(inviter.status.approvalNotice != nil && inviter.status.error != nil, "The outage closed the invitation.")
        try inviter.call { $0.retry() }
        try wait("The inviter did not recover.") { inviter.status.membershipAvailable }
        try expect(inviter.status.approvalNotice == nil && inviter.approval == retryCandidate && third.approval == nil,
                   "Reconnecting sent or discarded the approval.")
        FileHandle.standardError.write(Data("syncinvitation approval\n".utf8))
        try inviter.call { try $0.approvePairing() }
        try wait("Missing joiner retry approval.") { third.approval != nil }
        try expect(third.approval != firstKey, "The cancelled device key was reused.")
        try third.call { try $0.approvePairing() }
        try wait("The new invitation did not admit a new device.") { inviter.status.devices.count == 3 && third.status.setupAvailable }
        try wait("The joining workspace did not report the automatic preview limit.") {
            third.status.error == "Sync is busy. Retry in 60 seconds." && third.status.retryAt != nil
        }
        pump(seconds: lifetime + 10)
        guard let preview = third.preview, preview.contains("mapping_options"), third.status.error == nil,
              third.status.retryAt == nil, let delay = local.slot.retryDelay, delay >= .seconds(60) else {
            throw CoreError.Store(message: "The automatic preview did not resume after Retry-After.")
        }
        FileHandle.standardError.write(Data("syncinvitation automatic preview resumed after \(delay)\n".utf8))
        try expect(inviter.status.invitationNotice == nil, "A used invitation was reported as expired.")
        let choices = try profileMapping(preview) ?? "{}"
        try third.call { sync in
            let approved = try sync.preview(choices: choices)
            try sync.approvePreview(approved, choices: choices)
            FileHandle.standardError.write(Data("syncinvitation installed\n".utf8))
        }
        try wait("The new pairing did not install.") { third.status.active && !third.status.resumingPairing }
        do {
            try third.call { try $0.cancelPairing() }
            throw CoreError.Store(message: "An installed pairing was cancelled.")
        } catch CoreError.Store("This Mac has already installed sync.") {}
        try expect(pending.activated && local.store.replicaActive(), "Cancellation damaged the installed pairing.")
    }

    private static func run(root: URL, checkCard: (WorkspaceSync) throws -> Void) throws {
        let first = try profile(root: root, name: "first")
        let second = try profile(root: root, name: "second")
        guard !first.store.replicaActive(), !second.store.replicaActive() else {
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
        let confirmed = try channel.confirmReplica(workspace: first.store, candidate: verified, group: sponsor, platform: first.slot)
        try sponsor.pairingSend(rendezvous: id, ordinal: 2, payload: confirmed, platform: first.slot)
        let confirmation = try required(candidate.pairingInbox(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 2, platform: second.slot))
        let target = try finished.joiner.target(payload: confirmation, now: timestamp)
        let admission = try finished.joiner.confirm(workspace: second.store, device: candidate, target: target, now: timestamp)
        try second.store.initialSyncBackup(path: second.backup)
        do {
            let expired = TestCredentials()
            let reservation = SyncReservedPairing(slot: reservation.slot, expires: timestamp, now: timestamp)
            try expired.save(WorkspaceSync.approvedPair(deployment: deployment, rendezvous: id, device: candidate,
                reservation: reservation, message: admission, backup: second.backup), as: .pairing)
            let restarted = Peer(second, credentials: expired)
            try wait("The restarted workspace kept waiting past the invitation deadline.") {
                restarted.status.error == WorkspaceSyncStatus.invitationUnavailable
            }
            try expect(!restarted.status.canRetry, "An expired invitation still offered Retry.")
            try checkCard(restarted.sync)
        }
        let savedPair = try WorkspaceSync.approvedPair(deployment: deployment, rendezvous: id, device: candidate,
            reservation: reservation, message: admission, backup: second.backup)
        let credentialSlot = TestCredentials()
        try credentialSlot.save(savedPair, as: .pairing)
        let waiting = WorkspaceSync(store: second.store, path: second.backup, platform: second.slot,
                                    slot: credentialSlot, installed: {})
        waiting.retry()
        try checkCard(waiting)
        let admitted = try required(sponsor.pairingInbox(rendezvous: id, ordinal: 4, platform: first.slot))
        try channel.admitReplica(workspace: first.store, payload: admitted, group: sponsor, platform: first.slot)
        let storedPair: WorkspaceSync.SavedGroup
        do {
            let restarted = WorkspaceSync(store: second.store, path: second.backup, platform: second.slot,
                                          slot: credentialSlot, installed: {})
            second.slot.missingOnce = "/bootstrap?"
            restarted.start()
            storedPair = try withExtendedLifetime(restarted) {
                guard credentialSlot.completedPair.wait(timeout: .now() + 45) == .success,
                      let keys = try credentialSlot.read(.group) else {
                    throw CoreError.Store(message: "The restarted workspace did not finish its approved pairing.")
                }
                return try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: keys)
            }
        }
        let resumed = WorkspaceSync(store: second.store, path: second.backup, platform: second.slot,
                                    slot: credentialSlot, installed: {})
        resumed.retry()
        try checkCard(resumed)
        let joined = try restoreReplicaGroup(bytes: storedPair.credentials, platform: second.slot)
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
        let directory = SyncProfileDirectory.newName()
        try FileManager.default.createDirectory(at: root.appendingPathComponent("first/User Data/" + directory), withIntermediateDirectories: false)
        try first.store.registerRegularProfiles(directories: [directory])
        _ = try first.store.createSpaceInProfile(windowId: "window", name: "Retry check", spaceId: "retry", directory: directory)
        try exchange(first, leftCredentials)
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
        _ = try second.store.createSpace(windowId: "window", name: "Return", spaceId: "return")
        try exchange(second, rightCredentials)
        try exchange(first, leftCredentials)
        try expect(first.store.snapshot(windowId: "window").spaces.contains { $0.id == "return" },
                   "The inviting workspace did not receive the paired edit.")
        try changes(root: root, first: first, keys: leftCredentials, deployment: deployment)
    }

    private static func changes(root: URL, first: ProfileFixture, keys: Data, deployment: SyncDeployment) throws {
        let slot = first.slot.credentials
        try slot.installAdmission(WorkspaceSync.SavedGroup(credentials: keys, backup: first.backup, creator: true, replica: true))
        func open(_ profile: ProfileFixture) -> WorkspaceSync {
            let userData = URL(fileURLWithPath: profile.backup).deletingLastPathComponent().appendingPathComponent("User Data")
            return WorkspaceSync(store: profile.store, path: profile.backup, platform: profile.slot,
                                 slot: profile.slot.credentials, userData: userData, installed: {})
        }
        func change(_ lost: [Data]) throws -> String {
            let now = Date().timeIntervalSince1970
            Thread.sleep(forTimeInterval: 60 - now.truncatingRemainder(dividingBy: 60))
            let source = open(first)
            let review = try source.reviewRotation(lost: lost)
            let phrase = try source.showPhrase().words
            let keep = review.candidates.filter { !lost.contains($0) }
            try source.confirmRotation(review, keep: keep)
            try source.advanceRotation(cancel: true)
            let after = try source.reviewRotation(lost: lost)
            try expect(try source.showPhrase().words == phrase && after == review, "Cancel changed the phrase or devices.")
            try source.confirmRotation(after, keep: keep)
            let restarted = open(first)
            for _ in 0..<128 {
                if case .unseen(let hash) = try restarted.advanceRotation() {
                    let next = try restarted.showPhrase().words
                    try expect(next != phrase, "The recovery phrase did not change.")
                    try restarted.phraseSeen(hash)
                    return next
                }
            }
            throw CoreError.Store(message: "The confirmed change did not finish.")
        }
        let phrase = try change([])
        let third = try profile(root: root, name: "recovered")
        let join = open(third)
        _ = try join.beginRecovery(phrase: phrase, deployment: deployment)
        join.closePreview()
        try expect(try third.slot.recoveryRead() == nil && !third.store.replicaActive(), "Cancelled recovery joined the group.")
        let initial = try join.beginRecovery(phrase: phrase, deployment: deployment)
        let choices = initial.initial.readiness ? "{}" : try profileMapping(initial.initial.previewJson) ?? "{}"
        let review = try join.reviewRecovery(lost: [], choices: choices)
        try expect(review.initial.readiness, "Recovery needs more answers.")
        try expect(review.devices.count == 2, "Unexpected recovery devices.")
        try join.reviewRecoveryMerge(keep: [])
        try join.approvePreview(review.initial, choices: choices)
        let resumed = open(third)
        for _ in 0..<128 {
            if try third.slot.recoveryRead() == nil { break }
            try resumed.resumeRecovery()
        }
        try expect(try third.slot.recoveryRead() == nil && third.store.replicaActive(), "Recovery did not finish.")
        let previous = try required(third.slot.credentials.read())
        let directory = root.appendingPathComponent("copy")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try FileManager.default.copyItem(at: root.appendingPathComponent("recovered/User Data"),
                                         to: directory.appendingPathComponent("User Data"))
        let path = directory.appendingPathComponent("workspace.sqlite").path
        try third.store.initialSyncBackup(path: path)
        let copy = TestSlot(path: path, name: "copy")
        try copy.credentials.save(previous)
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: copy)
        let restored = ProfileFixture(store: store, slot: copy, backup: directory.appendingPathComponent("before.sqlite").path)
        let writer = open(restored)
        writer.retry()
        let cancelled = try writer.reviewReplacement()
        try expect(try copy.credentials.read() == previous, "Replacement changed credentials before approval.")
        let approved = try writer.reviewReplacement()
        try expect(approved.oldDevice == cancelled.oldDevice, "Replacement changed the previous identity.")
        copy.offline = true
        do {
            try writer.confirmReplacement(approved)
            throw CoreError.Store(message: "Offline replacement unexpectedly succeeded.")
        } catch {
            let interrupted = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: required(copy.credentials.read()))
            guard interrupted.replacement == approved else { throw error }
        }
        copy.offline = false
        try open(restored).resumeReplacement()
        let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: required(copy.credentials.read()))
        try expect(try store.replicaWriterIdentity(bytes: saved.credentials).device == approved.newDevice, "Replacement did not resume.")
        _ = try change([approved.newDevice])
        let current = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: required(slot.read()))
        let devices = try restoreReplicaGroup(bytes: current.credentials, platform: first.slot).replicaDevices()
        try expect(devices.count == 2 && !devices.contains { $0.id == approved.newDevice }, "Removal did not finish.")
    }

    private static func exchange(_ profile: ProfileFixture, _ credentials: Data) throws {
        for _ in 0..<10 {
            let result = try profile.store.runReplicaSync(bytes: credentials, platform: profile.slot, periodic: false, flush: false)
            if result.progress == .current && result.pending == 0 { return }
            if case let .wait(deadline, now) = result.progress { Thread.sleep(forTimeInterval: Double(max(deadline, now) - now)) }
        }
        throw CoreError.Store(message: "The workspace did not finish syncing.")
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
        let slot = TestSlot(path: path, name: name)
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
        try store.registerRegularProfiles(directories: ["Default"])
        return ProfileFixture(store: store, slot: slot, backup: profile.appendingPathComponent("before.sqlite").path)
    }

    private static func profileMapping(_ preview: String) throws -> String? {
        let value = try JSONSerialization.jsonObject(with: Data(preview.utf8)) as? [String: Any]
        let options = value?["mapping_options"] as? [String: [String: [[String: String]]]]
        guard let local = options?["local"]?["profiles"]?.first?["id"],
              let profiles = options?["shared"]?["profiles"], let shared = (profiles.first { $0["label"]?.contains("Shared check") == true } ?? profiles.first)?["id"] else { return nil }
        var directories: [String: String] = [:]
        for profile in profiles where profile["id"] != shared {
            if let id = profile["id"] { directories[id] = SyncProfileDirectory.newName() }
        }
        let data = try JSONSerialization.data(withJSONObject: ["profiles": [local: shared], "directories": directories])
        return String(decoding: data, as: UTF8.self)
    }

    private static func install(group: SyncGroupAction, profile: ProfileFixture, creator: Bool) throws {
        var choices = "{}"
        var preview = try creator
            ? group.replicaPreview(backup: profile.backup, choices: choices, platform: profile.slot)
            : group.joinReplicaPreview(workspace: profile.store, backup: profile.backup, choices: choices, platform: profile.slot)
        if !creator && !preview.readiness {
            if let mapping = try profileMapping(preview.previewJson) {
                choices = mapping
                preview = try group.joinReplicaPreview(workspace: profile.store, backup: profile.backup, choices: choices, platform: profile.slot)
            }
        }
        guard preview.readiness else {
            let value = try JSONSerialization.jsonObject(with: Data(preview.previewJson.utf8)) as? [String: Any]
            let conflicts = (value?["questions"] as? [[String: Any]])?.compactMap { $0["field"] as? String } ?? []
            throw CoreError.Store(message: "Fixture preview needs choices: " + conflicts.joined(separator: ", "))
        }
        try group.installReplica(workspace: profile.store, backup: profile.backup, approval: preview.approval,
                                 choices: choices, platform: profile.slot)
        try exchange(profile, group.credentialBytes())
    }

    private static func required(_ data: Data?) throws -> Data {
        guard let data else { throw CoreError.Store(message: "Pairing message missing from local relay.") }
        return data
    }
}
