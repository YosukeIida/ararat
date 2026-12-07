import AraratKit
import SwiftUI

public struct SettingsSearchEngine: Equatable, Identifiable {
    public let id: String
    public let name: String
    public let selected: Bool

    public init(id: String, name: String, selected: Bool) {
        self.id = id
        self.name = name
        self.selected = selected
    }
}

@MainActor
public protocol SearchEngineSettingsHost {
    func searchEngines(profile: String, completion: @escaping ([SettingsSearchEngine]) -> Void)
    func setDefaultSearchEngine(profile: String, id: String, completion: @escaping (Bool) -> Void)
}

extension SettingsModel {
    func profileDisplayName(_ directory: String) -> String {
        snapshot.profileDisplayName(directory)
    }

    func siteSummary(_ row: SettingsSiteRow) -> String {
        Self.siteSummary(row, profiles: siteProfiles, profileName: profileDisplayName(row.profile))
    }

    func renameProfile(_ directory: String, name: String) {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        error = nil
        let generation = contextGeneration
        adapter.renameProfile(directory, name: name) { [weak self] result in
            guard let self, generation == self.contextGeneration else { return }
            switch result {
            case .success(let snapshot):
                self.update(snapshot: snapshot)
                self.publish(snapshot)
            case .failure(let error):
                self.error = error.localizedDescription
            }
        }
    }

    func readSearchEngines(_ directory: String) {
        guard !profileSearchWrites.contains(directory) else { return }
        guard let searchEnginesHost else {
            profileSearchEngines[directory] = []
            return
        }
        let request = UUID()
        profileSearchRequests[directory] = request
        searchEnginesHost.searchEngines(profile: directory) { [weak self] engines in
            guard let self, self.profileSearchRequests[directory] == request else { return }
            self.profileSearchRequests.removeValue(forKey: directory)
            self.profileSearchEngines[directory] = engines
        }
    }

    func setDefaultSearchEngine(_ id: String, profile directory: String) {
        guard let searchEnginesHost,
              profileSearchEngines[directory]?.contains(where: { $0.id == id && !$0.selected }) == true else {
            return
        }
        profileSearchWrites.insert(directory)
        profileSearchRequests.removeValue(forKey: directory)
        profileSearchEngines.removeValue(forKey: directory)
        searchEnginesHost.setDefaultSearchEngine(profile: directory, id: id) { [weak self] ok in
            guard let self else { return }
            self.profileSearchWrites.remove(directory)
            self.error = ok ? nil : "Could not change the default search engine."
            self.readSearchEngines(directory)
        }
    }
}

struct SettingsProfilesSection: View {
    @ObservedObject var model: SettingsModel

    var body: some View {
        VStack(spacing: SettingsMetrics.cardGap) {
            ForEach(model.snapshot.profiles, id: \.directory) { profile in
                SettingsProfileCard(model: model, profile: profile, name: profile.name)
            }
        }
    }
}

private struct SettingsProfileCard: View {
    @ObservedObject var model: SettingsModel
    let profile: WorkspaceProfile
    @State var name: String

    private var trimmedName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var canSave: Bool { !trimmedName.isEmpty && trimmedName != profile.name }
    private var nameRow: String { "profile-name-\(profile.directory)" }
    private var searchRow: String { "profile-search-\(profile.directory)" }

    private func save() {
        guard canSave else { return }
        model.renameProfile(profile.directory, name: trimmedName)
    }

    var body: some View {
        SettingsGroupCard {
            SettingsCardRow(first: true, hit: model.highlighted == nameRow,
                            marker: SettingsModel.rowMarker(nameRow)) {
                Text("Profile name").frame(maxWidth: .infinity, alignment: .leading)
                TextField("Profile name", text: $name)
                    .labelsHidden()
                    .accessibilityLabel("Profile name for \(profile.name)")
                    .onSubmit(save)
                Button("Save", action: save).disabled(!canSave)
            }.id(nameRow)
            SettingsCardRow(hit: model.highlighted == searchRow, marker: SettingsModel.rowMarker(searchRow)) {
                Text("Default search engine").frame(maxWidth: .infinity, alignment: .leading)
                enginePicker
            }.id(searchRow)
        }
        .onAppear { model.readSearchEngines(profile.directory) }
        .onChange(of: profile.name) { _, updated in name = updated }
    }

    @ViewBuilder
    private var enginePicker: some View {
        if let engines = model.profileSearchEngines[profile.directory] {
            if engines.isEmpty {
                Text("Unavailable").foregroundStyle(.secondary)
            } else {
                let selected = engines.first(where: \.selected)?.id
                Picker("Default search engine", selection: Binding(
                    get: { selected },
                    set: { if let id = $0 { model.setDefaultSearchEngine(id, profile: profile.directory) } }
                )) {
                    if selected == nil { Text("Choose…").tag(nil as String?) }
                    ForEach(engines) { engine in Text(engine.name).tag(Optional(engine.id)) }
                }
                .labelsHidden()
                .accessibilityLabel("Default search engine for \(profile.name)")
                .disabled(engines.allSatisfy(\.selected))
            }
        } else {
            ProgressView().controlSize(.small).accessibilityLabel("Loading search engines")
        }
    }
}
