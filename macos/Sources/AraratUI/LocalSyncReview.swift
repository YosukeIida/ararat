import AraratKit
import SwiftUI

struct LocalSyncRow: Decodable, Sendable {
    let key: SyncRecordKey
    let kind: String
    let name: String
    let url: String?
    let replaces_name: String?
    let replaces_url: String?
    let space: String?
    let group: String?
    let kept: Bool
    let reason: String?
    let oversized: OversizedRecord?

    var isRule: Bool { key.kind == "routing_rule" }
    var label: String { "\(kind) · \(isRule ? name : String(name.prefix(512)))" }

    static func load(_ sync: WorkspaceSync) throws -> [Self] {
        try JSONDecoder().decode([Self].self, from: Data(sync.localSyncRows().utf8))
    }
}

struct LocalSyncReview: Decodable, Sendable {
    let rows: [LocalSyncRow]
    let approval: String

    var sending: [LocalSyncRow] { rows.filter { !$0.kept } }
    var staying: [LocalSyncRow] { rows.filter(\.kept) }

    @MainActor func confirm(_ keys: [SyncRecordKey],
                            presentSheet: (NSAlert, @escaping (NSApplication.ModalResponse) -> Void) -> Void,
                            send: @escaping @MainActor () -> Void) {
        let alert = NSAlert()
        alert.messageText = "Include in Sync Again?"
        let content = NSHostingView(rootView: ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("Send to your other Macs").bold()
                if sending.isEmpty { Text("Nothing to send.") }
                LocalSyncList(rows: sending)
                if !staying.isEmpty {
                    Text("Keep on This Mac").bold()
                    LocalSyncList(rows: staying, selected: Set(keys))
                }
            }.frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
        }.frame(width: 420, height: 300))
        content.frame.size = content.fittingSize
        alert.accessoryView = content
        alert.addButton(withTitle: "Include Again").isEnabled = !sending.isEmpty
        alert.addButton(withTitle: "Cancel")
        presentSheet(alert) { response in
            guard response == .alertFirstButtonReturn else { return }
            send()
        }
    }

    @MainActor static func failure(_ error: Error) -> NSAlert {
        let alert = NSAlert()
        alert.messageText = "Couldn’t Include Items in Sync"
        alert.informativeText = (error as? CoreError)?.storeMessage ?? error.localizedDescription
        return alert
    }

    @MainActor static func present(_ keys: [SyncRecordKey], sync: WorkspaceSync, in window: NSWindow,
                                   refresh: @escaping @MainActor @Sendable () -> Void = {}) {
        sync.perform({ sync in
            let selected = String(decoding: try JSONEncoder().encode(keys), as: UTF8.self)
            let json = try sync.includeLocal(selected, approval: nil)
            return (selected, try JSONDecoder().decode(Self.self, from: Data(json.utf8)))
        }) { result in
            do {
                let (selected, review) = try result.get()
                review.confirm(keys, presentSheet: { alert, completion in
                    alert.beginSheetModal(for: window, completionHandler: completion)
                }) {
                    sync.perform({ try $0.includeLocal(selected, approval: review.approval) }) { result in
                        if case .failure(let error) = result { failure(error).beginSheetModal(for: window, completionHandler: nil) }
                        refresh()
                    }
                }
            } catch {
                failure(error).beginSheetModal(for: window, completionHandler: nil)
            }
        }
    }
}

struct LocalSyncList: View {
    let rows: [LocalSyncRow]
    var selected: Set<SyncRecordKey> = []
    var include: (([SyncRecordKey]) -> Void)?

    var groups: [[LocalSyncRow]] {
        Dictionary(grouping: rows, by: \.space).values.sorted {
            ($0.first?.group ?? "", $0.first?.space ?? "") < ($1.first?.group ?? "", $1.first?.space ?? "")
        }
    }

    var body: some View {
        LazyVStack(alignment: .leading) {
            ForEach(groups, id: \.first?.space) { group in
                let title = String((group.first?.group ?? "Other Items").prefix(512))
                HStack {
                    Text(verbatim: title).fontWeight(.medium).lineLimit(1)
                    if let include, group.first?.space != nil {
                        Button("Include All in This Space Again…") { include(group.map(\.key)) }
                            .accessibilityLabel(Text("Include All in \(title) Again"))
                    }
                }
                ForEach(group, id: \.key) { row in
                    VStack(alignment: .leading) {
                        HStack {
                            Text(verbatim: row.label).lineLimit(row.isRule ? nil : 1)
                                .fixedSize(horizontal: false, vertical: true)
                            if let include {
                                Button("Include Again…") { include([row.key]) }
                                    .accessibilityLabel(Text("Include \(row.label) Again"))
                            }
                        }
                        if let url = row.url { Text(verbatim: String(url.prefix(512))).lineLimit(1).foregroundStyle(.secondary) }
                        if let name = row.replaces_name { Text("Replaces shared name “\(String(name.prefix(512)))”").lineLimit(1) }
                        if let url = row.replaces_url { Text("Replaces shared URL \(String(url.prefix(512)))").lineLimit(1) }
                        if let record = row.oversized {
                            OversizedNotice(record: record, keep: nil)
                        } else if let reason = row.reason, row.kept {
                            Text(verbatim: reason).foregroundStyle(.secondary)
                        } else if selected.contains(row.key) && row.kept {
                            Text("A Space, folder, or profile it needs is still on this Mac only.").foregroundStyle(.secondary)
                        } else if !selected.isEmpty {
                            Text("Not selected").foregroundStyle(.secondary)
                        }
                    }
                }
            }
        }
    }
}
