import AraratKit
import SwiftUI

struct LocalSyncRow: Decodable, Sendable {
    let key: SyncRecordKey
    let kind: String
    let name: String
    let url: String?
    let space: String?
    let group: String?
    let kept: Bool
    let oversized: OversizedRecord?

    var label: String { "\(kind) · \(name)" }

    static func load(_ sync: WorkspaceSync) throws -> [Self] {
        try JSONDecoder().decode([Self].self, from: Data(sync.localSyncRows().utf8))
    }
}

struct LocalSyncReview: Decodable, Sendable {
    let rows: [LocalSyncRow]
    let approval: String

    var sending: [LocalSyncRow] { rows.filter { !$0.kept } }
    var staying: [LocalSyncRow] { rows.filter(\.kept) }

    @MainActor func confirm(_ keys: [SyncRecordKey], in window: NSWindow, send: @escaping @MainActor () -> Void) {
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
        alert.beginSheetModal(for: window) { response in
            guard response == .alertFirstButtonReturn else { return }
            send()
        }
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
                review.confirm(keys, in: window) {
                    sync.perform({ try $0.includeLocal(selected, approval: review.approval) }) { result in
                        if case .failure(let error) = result { NSAlert(error: error).beginSheetModal(for: window, completionHandler: nil) }
                        refresh()
                    }
                }
            } catch {
                NSAlert(error: error).beginSheetModal(for: window, completionHandler: nil)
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
        ForEach(groups, id: \.first?.space) { group in
            HStack {
                Text(verbatim: group.first?.group ?? "Other Items").fontWeight(.medium)
                if let include, group.first?.space != nil {
                    Button("Include All in This Space Again…") { include(group.map(\.key)) }
                }
            }
            ForEach(group, id: \.key) { row in
                VStack(alignment: .leading) {
                    HStack {
                        Text(verbatim: row.label)
                        if let include {
                            Button("Include Again…") { include([row.key]) }
                                .accessibilityLabel(Text("Include \(row.label) Again"))
                        }
                    }
                    if let url = row.url { Text(verbatim: url).foregroundStyle(.secondary) }
                    if let record = row.oversized {
                        OversizedNotice(record: record, keep: nil)
                    } else if selected.contains(row.key) && row.kept {
                        Text("Its parent is still on this Mac only.").foregroundStyle(.secondary)
                    } else if !selected.isEmpty {
                        Text("Not selected").foregroundStyle(.secondary)
                    }
                }
            }
        }
    }
}
