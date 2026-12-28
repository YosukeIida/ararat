import AraratKit
import SwiftUI

struct SyncDeviceList {
    let ids: [Data]
    private let names: [Data: String]

    static func hex(_ id: Data) -> String {
        id.map { String(format: "%02x", $0) }.joined()
    }

    static func shortID(_ id: Data) -> String { hex(id.prefix(5)) }

    init(_ ids: [Data], label: (Data) -> String = { "Mac " + SyncDeviceList.shortID($0) }) {
        self.ids = ids
        let labels = ids.map(label)
        names = Dictionary(zip(ids, zip(ids, labels).map { id, name in
            guard labels.filter({ $0 == name }).count > 1 else { return name }
            let collision = ids.contains { $0 != id && $0.prefix(4) == id.prefix(4) }
            return name + " · " + Self.hex(collision ? id : id.prefix(4))
        }), uniquingKeysWith: { first, _ in first })
    }

    func name(_ id: Data) -> String { names[id] ?? "Mac " + Self.shortID(id) }
}

struct SyncRemoval {
    let devices: SyncDeviceList
    let lost: [Data]
    let candidates: [Data]
    var related: [Data] { candidates.filter { !lost.contains($0) } }
    func removing(_ keep: Set<Data>) -> [Data] {
        lost + related.filter { !keep.contains($0) }
    }
}

struct SyncDeviceConfirmation<Details: View>: View {
    let title: String
    let action: String
    let destructive: Bool
    let confirm: () -> Void
    let cancel: () -> Void
    @ViewBuilder let details: () -> Details

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(verbatim: title).font(.title2).accessibilityAddTraits(.isHeader)
                    details()
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel, action: cancel).keyboardShortcut(.defaultAction)
                Button(action, role: destructive ? .destructive : nil, action: confirm)
            }
        }
        .onExitCommand(perform: cancel)
        .interactiveDismissDisabled()
        .padding(24).frame(width: 510, height: 420)
    }
}

struct SyncRemovalSummary: View {
    let removal: SyncRemoval
    let keep: Set<Data>

    var body: some View {
        list("Devices to remove", removal.removing(keep))
        list("Devices to keep", removal.related.filter(keep.contains))
    }

    @ViewBuilder private func list(_ title: String, _ ids: [Data]) -> some View {
        if !ids.isEmpty {
            Text(title).bold()
            ForEach(ids, id: \.self) { id in
                Text(verbatim: removal.devices.name(id))
                Text(verbatim: SyncDeviceList.hex(id)).font(.caption.monospaced())
            }
        }
    }
}

extension SyncRemovalSummary {
    init(_ confirmed: WorkspaceSyncStatus.Removal) {
        let selection = confirmed.selection
        self.init(removal: SyncRemoval(devices: SyncDeviceList(confirmed.devices), lost: selection.lost,
                                       candidates: selection.reviewed), keep: Set(selection.keep))
    }
}

struct SyncDeviceChoices: View {
    let devices: SyncDeviceList
    let ids: [Data]
    let keeping: Bool
    @Binding var selected: Set<Data>

    var body: some View {
        ForEach(ids, id: \.self) { id in
            Toggle(isOn: Binding(get: { selected.contains(id) }, set: {
                if $0 { selected.insert(id) } else { selected.remove(id) }
            })) {
                VStack(alignment: .leading) {
                    Text(verbatim: (keeping ? "Keep " : "") + devices.name(id))
                    Text(verbatim: SyncDeviceList.hex(id)).font(.caption.monospaced())
                }
            }
        }
    }
}

extension SyncRemoval {
    var explanation: String {
        let reason = lost.isEmpty
            ? "These devices joined with a recovery phrase, or were added by a device that did."
            : "These devices were added by a device you’re removing, or with a recovery phrase."
        return reason + " They lose access unless you choose to keep them. A listed device may be one of your Macs."
    }
}

extension WorkspaceSyncStatus {
    var notRemovedMessage: String? {
        guard !notRemoved.isEmpty else { return nil }
        let names = SyncDeviceList(notRemoved)
        let subject = notRemoved.map(names.name).joined(separator: ", ")
        let verb = notRemoved.count == 1 ? "was" : "were"
        let next = recovery.blocksSync ? "When recovery finishes, you can remove \(notRemoved.count == 1 ? "it" : "them") in Devices." : "In Devices, click Remove…"
        return "\(subject) \(verb) not removed. \(next)"
    }

    var deviceList: SyncDeviceList { SyncDeviceList(devices.map(\.id)) }

    enum RecoveryAction { case reviewDevices, reviewMerge, retry, resume }

    var recoveryAction: RecoveryAction? {
        switch recovery {
        case .review: return .reviewDevices
        case .needsApproval: return .reviewMerge
        case .pending where rotationLimit != nil: return .retry
        case .pending where error != nil: return .resume
        default: return nil
        }
    }


    var operationMessage: String? {
        switch recovery {
        case .pending:
            if let rotationLimit { return rotationLimit.message(for: .recover) }
            if offerNewPhrase || error == Self.alreadyJoined { return error }
            return "Recovering this Mac…"
        case .retired:
            return "This sync group has been retired. Click Cancel Recovery so you can start a new sync group without losing your edits on this Mac."
        case .review:
            return "Review the sync group again. Enter your recovery phrase to check the device list."
        case .needsApproval:
            return Self.changedReview
        default: break
        }
        if let damage { return damage.message }
        if restoredWriter != nil {
            if let replacementCheckHeading { return replacementCheckHeading }
            if failureKind == .replacementHistoryNotCovered { return error }
            if reviewReplacementAgain {
                return "This copy or the sync group changed. Review the replacement again."
            }
            if replacing { return "Replacing this Mac in Devices…" }
            return replacementReason ?? "This Mac was restored from a backup. It can’t send edits yet. Review the replacement to reconnect this Mac."
        }
        switch rotation {
        case .idle: return nil
        case .review: return rotationLost == nil ? "Ararat couldn’t read the previous change. Check Devices before trying again." : Self.devicesChanged
        case .installing: return "Finishing sync on this Mac…"
        case .unseen: return "Save your new recovery phrase. Your previous phrase no longer works."
        case .pending(let lost):
            guard let lost = lost ?? rotationLost else { return "Ararat can’t read which devices were selected. Resume to check the change." }
            let name = lost.first.map(deviceList.name)
            if let rotationLimit { return rotationLimit.message(for: name.map(SyncRotationLimit.Operation.remove) ?? .changePhrase) }
            if error != nil && !canCancelRotation {
                return "Ararat couldn’t confirm whether the change went through. Resume to check."
            }
            return name.map { "Removing “\($0)”…" } ?? "Changing the recovery phrase…"
        }
    }
}

extension SyncLocalDamage {
    var message: String {
        "Ararat can’t read some of the sync data saved on this Mac. " + (self == .position
            ? "Your spaces, tabs and unsent edits stay on this Mac."
            : "Your spaces and tabs stay on this Mac, including tabs you added.")
    }

    var consequence: String {
        if self == .position {
            return "Ararat will remove the damaged record. If asked, choose Review Replacement to sync again. If this Mac hasn’t synced for a long time, the next step may ask you to discard its unsent edits to match the sync group. Without this record, Ararat can’t tell whether the sync server is hiding newer changes."
        }
        let deleted = self == .state ? " Tabs you deleted on other Macs may also come back on all your Macs." : ""
        let moved = self == .state ? "moved, archived or restored" : "moved or archived"
        return "Ararat will remove any sync keys saved on this Mac. You’ll need another Mac in the group or the recovery phrase. If this is the only Mac in the group, you’ll need the recovery phrase. If your latest changes weren’t sent, tabs you \(moved) may appear twice, items you deleted may come back, and settings and shortcuts you reset may change back.\(deleted) Afterward, remove this Mac’s earlier entry under Devices."
    }

    func phraseNotice(saved: Bool) -> String? {
        if self == .position { return nil }
        return saved
            ? "This Mac still has a recovery phrase saved. If you don’t have a copy, save it before you repair. If the phrase was changed on another Mac, the one saved here may no longer work."
            : "Ararat can’t read a recovery phrase on this Mac. Use the copy you saved, or pair with another Mac in the group."
    }
}

extension WorkspaceSync.Replacement {
    var discards: Bool { (reset?.edits ?? 0) > 0 }
    var discardWarning: String? { discards ? "The discarded edits can’t be recovered." : nil }
    var title: String {
        guard let n = reset?.edits else { return "Replace this Mac in Devices?" }
        if n == 0 { return "Match this Mac to the sync group?" }
        return n == 1 ? "Discard 1 local edit and match the sync group?" : "Discard \(n) local edits and match the sync group?"
    }
    var detail: String {
        guard let n = reset?.edits else {
            return "This copy will keep its unsent edits. If you still use the original Mac, it will stop syncing until you pair it again."
        }
        if n == 0 { return "To sync again, match this Mac to the sync group." }
        return n == 1
            ? "It has 1 local edit that hasn’t been sent. To sync again, discard it and match this Mac to the sync group."
            : "It has \(n) local edits that haven’t been sent. To sync again, discard them and match this Mac to the sync group."
    }
}

extension WorkspaceSyncStatus {
    var phraseNotice: String? {
        guard phraseChanged, rotation == .idle else { return nil }
        return "The recovery phrase changed after this backup was made. Check that you have the current phrase in Sync settings."
    }

    var earlierEntryNotice: String? {
        guard canRejoin, let earlierDevice else { return nil }
        return "This Mac’s earlier entry (\(SyncDeviceList.shortID(earlierDevice))) is still in the group. On another Mac, remove it under Devices. If the group already has 8 Macs, do this before you pair. If you join with a recovery phrase, select this entry in the list instead."
    }

    var movedNotice: String? {
        if let earlierDevice, devices.contains(where: { $0.id == earlierDevice && !$0.own }) {
            return "This Mac’s earlier entry (\(SyncDeviceList.shortID(earlierDevice))) is still in the group. Remove it under Devices."
        }
        guard let id = previousDevice, devices.contains(where: { $0.id == id && !$0.own }) else { return nil }
        return "If you no longer use your previous Mac (\(SyncDeviceList.shortID(id))), remove it under Devices."
    }
}
