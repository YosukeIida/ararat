import AraratKit
import SwiftUI

struct SyncDiscardConfirmation: Identifiable {
    let group: SyncHeldEdit
    var id: String { group.id }
    var count: Int { group.items.count }
    var title: String { count == 1 ? "Discard this local edit?" : "Discard these \(count) local edits?" }
    var action: String { count == 1 ? "Discard Local Edit" : "Discard \(count) Local Edits" }
    var introduction: String? {
        count > 1 ? "This will undo all \(count) edits shown below on this Mac." : nil
    }
    var warning: String {
        if count == 1, let item = group.items.first, item.address != nil, item.sharedName == nil,
           !item.deleted, !group.detached { return "You can’t undo this." }
        return "Other Macs won’t change. You can’t undo this."
    }

    func result(_ item: SyncHeldItem) -> String {
        if group.detached { return item.label }
        if item.deleted { return "“\(item.label)” will reappear on this Mac." }
        guard let shared = item.sharedName else {
            return "“\(item.label)” will be removed from this Mac. It hasn’t synced to the group."
        }
        if count == 1 {
            if let place = item.sharedPlace {
                return "“\(shared)” will return to \(place) on this Mac."
            }
            return "“\(item.label)” will return to \(shared) on this Mac."
        }
        return item.comparison
    }
}

private extension SyncHeldItem {
    var comparison: String {
        guard let sharedName else { return label }
        let sharedLabel = sharedPlace.map { "\($0) › \(sharedName)" } ?? sharedName
        return "On this Mac · \(label)\nIn the group · \(sharedLabel)"
    }
}

struct SyncHeldEdits: View {
    @ObservedObject var model: SyncSettingsModel
    private var reviews: [SyncHeldEdit] { model.status.pending?.reviews ?? [] }
    @State private var confirmation: SyncDiscardConfirmation?

    private var unavailable: Bool {
        model.busy || model.status.pending?.paused != false || model.status.restoredWriter != nil ||
            model.status.pinsPresent == false || model.status.reset != nil
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !reviews.isEmpty {
                Text(reviews.count == 1 ? "1 edit needs your attention." : "\(reviews.count) edits need your attention.")
                    .fontWeight(.medium)
            }
            ForEach(reviews, id: \.id) { group in
                if let first = group.items.first {
                    Divider()
                    Text(verbatim: group.detached || first.deleted ? first.label : first.comparison).fontWeight(.medium).textSelection(.enabled)
                    Text(verbatim: group.reason)
                    if group.detached {
                        if let address = first.address {
                            Text(verbatim: address).textSelection(.enabled)
                            Text("To keep both versions, open the saved address in a new tab.")
                        }
                    } else {
                        Text("If you keep this edit, Ararat will try to sync it again when the item changes or an update fixes the problem.")
                            .foregroundStyle(.secondary)
                    }
                    if group.items.count > 1 { RelatedEdits(group: group) }
                    Button("Discard Local Edit…") { confirmation = SyncDiscardConfirmation(group: group) }
                        .disabled(unavailable)
                }
            }
        }
        .onChange(of: reviews.map(\.id)) { _, ids in
            guard let confirmation, !ids.contains(confirmation.id) else { return }
            self.confirmation = nil
            model.error = "This item changed. Review the edits again."
        }
        .sheet(item: $confirmation) { choice in
            VStack(alignment: .leading, spacing: 16) {
                Text(verbatim: choice.title).font(.title2)
                if let introduction = choice.introduction { Text(verbatim: introduction) }
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(choice.group.items.indices, id: \.self) { index in
                            let item = choice.group.items[index]
                            Text(verbatim: choice.result(item)).textSelection(.enabled)
                            if let address = item.address {
                                Text(verbatim: address).textSelection(.enabled).foregroundStyle(.secondary)
                            }
                        }
                    }.frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: 260)
                .scrollBounceBehavior(.basedOnSize)
                Text(verbatim: choice.warning)
                HStack {
                    Spacer()
                    Button("Cancel", role: .cancel) { confirmation = nil }.keyboardShortcut(.defaultAction)
                    Button(choice.action, role: .destructive) {
                        confirmation = nil
                        model.run { try $0.discardSyncEdit(id: choice.id) }
                    }.disabled(unavailable)
                }
            }
            .padding(24).frame(width: 480)
            .onExitCommand { confirmation = nil }
        }
    }
}

private struct RelatedEdits: View {
    let group: SyncHeldEdit
    @State private var expanded = false

    var body: some View {
        if group.items.count == 2 {
            labels
        } else {
            DisclosureGroup(expanded ? "Hide related edits" : "Show \(group.items.count - 1) related edits",
                            isExpanded: $expanded) { labels }
        }
    }

    private var labels: some View {
        ForEach(group.items.indices.dropFirst(), id: \.self) { index in
            let item = group.items[index]
            Text(verbatim: group.detached || item.deleted ? item.label : item.comparison)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}
