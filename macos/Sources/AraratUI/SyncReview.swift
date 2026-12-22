import AraratKit
import SwiftUI

struct OversizedRecord: Decodable, Sendable {
    let key: SyncRecordKey
    let name: String
    let allowed: Bool
    let advice: String
}

struct SyncReview: Decodable {
    struct Option: Decodable, Identifiable {
        let id: String
        let label: String
    }

    struct Catalog: Decodable {
        let profiles: [Option]
    }

    struct Options: Decodable {
        let local: Catalog
        let shared: Catalog
    }

    struct Question: Decodable {
        let key: SyncRecordKey
        let field: String
        let title: String
        let result: String
        let detail: String
        let local: String
        let shared: String
    }

    let mapping_options: Options
    let profiles: [String: String]
    let missing: [String]
    let summary: [String]
    let questions: [Question]
    let oversized: [OversizedRecord]
    let blockers: [String]

    var pages: [Question] { questions.filter { $0.field == "kind.url" } }

    var remaining: String? {
        guard blockers.isEmpty else { return nil }
        let count = missing.isEmpty ? questions.count - max(0, pages.count - 1) : missing.count
        guard count > 0 else { return nil }
        return count == 1 ? "Answer 1 question to continue" : "Answer \(count) questions to continue"
    }
    var ready: Bool {
        missing.isEmpty && questions.isEmpty && oversized.isEmpty && blockers.isEmpty
    }
}

struct OversizedNotice: View {
    let record: OversizedRecord
    let keep: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text("\(record.name) is too large to sync.").fontWeight(.medium)
            Text(record.advice).foregroundStyle(.secondary)
            if record.allowed { Button("Keep on This Mac", action: keep) }
        }
    }
}

struct SyncReviewCard: View {
    let preview: SyncInitialPreview
    let notice: String?
    let choices: SyncSettingsChoices
    let update: (SyncSettingsChoices) -> Void
    let later: () -> Void
    let approve: () -> Void

    private var review: SyncReview? {
        try? JSONDecoder().decode(SyncReview.self, from: Data(preview.previewJson.utf8))
    }

    var body: some View {
        let data = review
        SettingsGroupCard(heading: "Review first sync") {
            VStack(alignment: .leading, spacing: 14) {
                if let notice { Text(notice) }
                if let data {
                    ForEach(data.blockers, id: \.self) { message in
                        let paragraphs = message.components(separatedBy: "\n\n")
                        Text(paragraphs[0]).foregroundStyle(.red)
                        ForEach(paragraphs.dropFirst(), id: \.self) { Text($0) }
                    }
                    ForEach(data.oversized, id: \.key) { record in
                        OversizedNotice(record: record) { change { $0.exclude(record) } }
                    }
                    if !data.mapping_options.shared.profiles.isEmpty {
                        profiles(data)
                    }
                    if data.missing.isEmpty && data.blockers.isEmpty {
                        if !data.summary.isEmpty || !choices.answers.isEmpty {
                            Divider()
                            VStack(alignment: .leading, spacing: 6) {
                                ForEach(Array(data.summary.enumerated()), id: \.offset) { _, text in
                                    Text(text)
                                }
                                ForEach(Array(choices.answers.enumerated()), id: \.offset) { _, answer in
                                    HStack {
                                        Text(answer.text)
                                        Spacer()
                                        Button("Change") { change { $0.reopen(answer) } }
                                            .accessibilityLabel("Change \(answer.text)")
                                    }
                                }
                            }
                        }
                        if !data.pages.isEmpty { pages(data.pages) }
                        ForEach(Array(data.questions.filter { $0.field != "kind.url" }.enumerated()), id: \.offset) { _, question in
                            row(question)
                        }
                    }
                } else {
                    Text("This review could not be read. Review later and update Ararat on both Macs.")
                }
                Divider()
                HStack {
                    Button("Review Later", action: later)
                    Spacer()
                    if let remaining = data?.remaining {
                        Text(remaining).foregroundStyle(.secondary)
                    }
                    Button("Enable Sync", action: approve)
                        .buttonStyle(.borderedProminent)
                        .disabled(!preview.readiness || data?.ready != true)
                        .accessibilityIdentifier("sync-approve-preview")
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func change(_ edit: (inout SyncSettingsChoices) -> Void) {
        var next = choices
        edit(&next)
        update(next)
    }

    private func profiles(_ data: SyncReview) -> some View {
        let local = data.mapping_options.local.profiles
        return VStack(alignment: .leading, spacing: 8) {
            Text(data.missing.isEmpty ? "Profiles on this Mac" : "Which profiles should open your shared tabs?").font(.headline)
            Text("Choose which profile on this Mac opens each shared profile. Sign-ins stay on each Mac.").foregroundStyle(.secondary)
            ForEach(data.mapping_options.shared.profiles) { shared in
                let partner = local.first { $0.id == shared.id || data.profiles[$0.id] == shared.id }
                let missing = data.missing.contains(shared.id)
                HStack {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("\(shared.label) on other Macs").fontWeight(.medium)
                        if let partner {
                            Text("Use \(partner.label) on this Mac").foregroundStyle(.secondary)
                        } else if !missing {
                            Text("Create a new profile on this Mac").foregroundStyle(.secondary)
                        }
                    }
                    Spacer()
                    if partner?.id != shared.id {
                        Menu(missing ? "Choose Profile" : "Change") {
                            ForEach(local) { option in
                                Button(option.label) { change { $0.pair(shared: shared.id, local: option.id) } }
                                    .disabled(data.mapping_options.shared.profiles.contains { $0.id == option.id })
                            }
                            Divider()
                            Button("Create a New Profile") { change { $0.pair(shared: shared.id, local: nil) } }
                        }.fixedSize()
                    }
                }
            }
        }
    }

    private func answer(_ questions: [SyncReview.Question], _ choice: String) {
        change { $0.answer(questions, choice) }
    }

    private func pages(_ questions: [SyncReview.Question]) -> some View {
        let count = questions.count
        let names = questions.prefix(4).map(\.title).joined(separator: ", ")
        return VStack(alignment: .leading, spacing: 7) {
            Divider()
            Text("Which pages should these tabs keep?").font(.headline)
            Text(count > 4 ? "\(names) and \(count - 4) more" : names)
            Text(count == 1 ? "Keeping both adds one tab." : "Keeping both adds \(count) tabs.").foregroundStyle(.secondary)
            ViewThatFits(in: .horizontal) {
                HStack { pageButtons(questions) }
                VStack(alignment: .leading) { pageButtons(questions) }
            }
        }
    }

    @ViewBuilder private func pageButtons(_ questions: [SyncReview.Question]) -> some View {
        Button("Pages on This Mac") { answer(questions, "Local") }
        Button("Pages on Other Macs") { answer(questions, "Remote") }
        Button("Keep Both") { answer(questions, "KeepBoth") }
    }

    private func row(_ question: SyncReview.Question) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            Divider()
            Text(question.title).font(.headline)
            if !question.detail.isEmpty { Text(question.detail).foregroundStyle(.secondary) }
            ViewThatFits(in: .horizontal) {
                HStack { buttons(question) }
                VStack(alignment: .leading) { buttons(question) }
            }
        }
    }

    @ViewBuilder private func buttons(_ question: SyncReview.Question) -> some View {
        Button("This Mac · \(question.local)") { answer([question], "Local") }
        Button("Other Macs · \(question.shared)") { answer([question], "Remote") }
    }
}
