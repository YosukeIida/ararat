import AraratKit
import SwiftUI

struct SyncDiscardConfirmation: Identifiable {
    let group: SyncHeldEdit
    var id: String { group.id }
    var count: Int { group.items.count }
    var title: String { count == 1 ? "Discard this local edit?" : "Discard these \(count) local edits?" }
    var action: String { count == 1 ? "Discard Local Edit" : "Discard \(count) Local Edits" }
    var warning: String {
        let effect = count == 1 ? "" : "This will undo all \(count) edits shown below on this Mac. "
        return effect + "Other Macs won’t change. You can’t undo this."
    }

    func result(_ item: SyncHeldItem) -> String {
        if group.detached { return item.label }
        if item.deleted { return "“\(item.label)” will reappear on this Mac." }
        guard let shared = item.sharedLabel else {
            return "“\(item.label)” will be removed from this Mac. It hasn’t synced to the group."
        }
        return "On this Mac · \(item.label)\nIn the group · \(shared)"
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
                    Text(verbatim: first.label).fontWeight(.medium).textSelection(.enabled)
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
            Text(verbatim: group.items[index].label)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}
