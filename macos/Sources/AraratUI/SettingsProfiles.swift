import AraratEngineAPI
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

public enum SettingsProfileDeletionState: Equatable {
    case idle
    case running(String, ARProfileDeletionPhase, canCancel: Bool)
    case cancelled(String)
    case cancelling(String)
    case cancellationCompleted(String, registered: Bool)
    case blocked(String, String)
    case deleted(String, String)
    case failed(String, String, canRetry: Bool)

    var blocksDeletion: Bool {
        switch self {
        case .cancelling, .blocked, .running, .failed(_, _, true): true
        default: false
        }
    }

    var message: String {
        switch self {
        case .idle: ""
        case .running(_, .preparing, _): "Preparing to delete the profile…"
        case .running(_, .downloads, _): "Waiting for this profile’s downloads to finish…"
        case .running(_, .beforeUnload, true): "Waiting for pages to close. Choosing to stay on a page cancels profile deletion."
        case .running(_, .beforeUnload, false): "Waiting for pages to close…"
        case .running: "Deleting the profile…"
        case .cancelled: "Profile deletion was canceled. No profile data was deleted."
        case .blocked(_, let reason): "\(reason) Choose Cancel Deletion to clear this pending deletion."
        case .cancelling: "Canceling profile deletion…"
        case .cancellationCompleted(_, true): "Profile deletion was canceled. The profile and its remaining data were kept."
        case .cancellationCompleted(_, false): "Profile deletion was canceled. The remaining profile data was kept. This profile is still unavailable."
        case .deleted: "Profile deleted."
        case .failed(_, let message, _): "Could not delete the profile. \(message)"
        }
    }

    @MainActor @ViewBuilder
    func deletionNotice(for profile: String) -> some View {
        if blocksDeletion && directory != profile {
            let reason = "Ararat can delete only one profile at a time."
            Text(reason)
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                .background(SettingsMarker(id: "profile-delete-wait-" + profile, text: reason))
        }
    }

    var directory: String? {
        switch self {
        case .idle: nil
        case .running(let directory, _, _), .cancelled(let directory),
             .blocked(let directory, _), .cancelling(let directory), .cancellationCompleted(let directory, _), .deleted(let directory, _), .failed(let directory, _, _): directory
        }
    }
}

extension SettingsModel {
    func profileDeletionLabel(_ directory: String) -> String {
        if case .deleted(_, let name) = profileDeletionState { return name }
        if let profile = snapshot.deletingProfile, profile.directory == directory { return profile.name }
        return profileLabel(directory)
    }

    func profileDisplayName(_ directory: String) -> String {
        snapshot.deletedElsewhere.first { $0.directory == directory }?.name ?? snapshot.profileDisplayName(directory)
    }

    func profileLabel(_ directory: String) -> String {
        disambiguatedProfileLabel(
            directory: directory,
            name: profileDisplayName(directory),
            otherNames: (snapshot.profiles + snapshot.deletedElsewhere).compactMap { $0.directory == directory ? nil : $0.name }
        )
    }

    func spacesInProfile(_ directory: String) -> [SpaceSnapshot] {
        snapshot.spaces.filter { $0.profileName == directory }
    }

    func canDeleteProfile(_ directory: String) -> Bool {
        requestProfileDeletion != nil && !profileDeletionState.blocksDeletion
            && !snapshot.spaces.isEmpty && snapshot.profiles.contains { $0.directory != directory }
            && (snapshot.profiles + snapshot.deletedElsewhere).contains { $0.directory == directory }
            && spacesInProfile(directory).isEmpty
    }

    func profilesForNewSpace(_ directory: String) -> [WorkspaceProfile] {
        if spacesInProfile(directory).isEmpty { return snapshot.profiles.filter { $0.directory == directory } }
        guard snapshot.spaces.allSatisfy({ $0.profileName == directory }) else { return [] }
        return snapshot.profiles.filter { $0.directory != directory }
    }

    func createSpace(_ name: String, inProfile directory: String, completion: @escaping WorkspaceAdapter.Completion<Void>) {
        let generation = contextGeneration
        adapter.createSpace(name: name, inProfile: directory) { [weak self] result in
            if let self, generation == self.contextGeneration, case .success(let snapshot) = result {
                self.update(snapshot: snapshot)
                self.publish(snapshot)
            }
            completion(result.map { _ in () })
        }
    }

    func siteSummary(_ row: SettingsSiteRow) -> String {
        Self.siteSummary(row, profiles: siteProfiles, profileName: profileDisplayName(row.profile))
    }

    func renameProfile(_ directory: String, name: String) {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        adapter.renameProfile(directory, name: name, completion: profileCompletion())
    }

    func keepAsNewProfile(_ directory: String) {
        adapter.keepAsNewProfile(directory, completion: profileCompletion())
    }

    private func profileCompletion() -> WorkspaceAdapter.Completion<WorkspaceSnapshot> {
        error = nil
        let generation = contextGeneration
        return { [weak self] result in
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
            ForEach(model.snapshot.deletedElsewhere, id: \.directory) { profile in
                SettingsGroupCard(heading: model.profileLabel(profile.directory), marker: "profile-card-" + profile.directory) {
                    SettingsCardRow(first: true) {
                        VStack(alignment: .leading, spacing: 5) {
                            Text("Deleted on another Mac")
                            Text("Any cookies, history, and passwords it has remain on this Mac.")
                                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        }.frame(maxWidth: .infinity, alignment: .leading)
                    }
                    SettingsCardRow {
                        model.profileDeletionState.deletionNotice(for: profile.directory)
                        Spacer()
                        Button("Delete Data…", role: .destructive) { model.requestProfileDeletion?(profile) }
                            .background(SettingsMarker(id: "profile-delete-" + profile.directory))
                            .disabled(!model.canDeleteProfile(profile.directory))
                            .accessibilityLabel("Delete Data… \(model.profileLabel(profile.directory))")
                        Button("Keep as New Profile") { model.keepAsNewProfile(profile.directory) }
                            .background(SettingsMarker(id: "profile-keep-" + profile.directory))
                            .disabled(model.profileDeletionState.blocksDeletion && model.profileDeletionState.directory == profile.directory)
                            .accessibilityLabel("Keep as New Profile \(model.profileLabel(profile.directory))")
                    }
                }
            }
        }
    }
}

struct SettingsProfileDeletionBanner: View {
    @ObservedObject var model: SettingsModel

    var body: some View {
        if let directory = model.profileDeletionState.directory {
            SettingsGroupCard {
                SettingsCardRow(first: true) {
                    if case .running = model.profileDeletionState {
                        ProgressView().controlSize(.small).accessibilityLabel("Deleting profile")
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        Text(model.profileDeletionLabel(directory))
                        Text(model.profileDeletionState.message)
                            .background(SettingsMarker(id: "profile-deletion-status-" + directory, text: model.profileDeletionState.message))
                            .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }.frame(maxWidth: .infinity, alignment: .leading)
                    switch model.profileDeletionState {
                    case .running(_, _, true):
                        Button("Cancel") { model.cancelProfileDeletion?() }
                            .background(SettingsMarker(id: "profile-delete-cancel-" + directory))
                    case .blocked:
                        Button("Cancel Deletion") { model.cancelProfileDeletion?() }
                            .background(SettingsMarker(id: "profile-delete-cancel-" + directory))
                    case .failed(_, _, true):
                        Button("Retry") { model.retryProfileDeletion?(directory) }
                    default: EmptyView()
                    }
                }
            }
            .padding(.horizontal, 19)
            .padding(.vertical, 6)
            .background(SettingsColor.page)
        }
    }
}

private struct SettingsProfileCard: View {
    @ObservedObject var model: SettingsModel
    let profile: WorkspaceProfile
    @State var name: String
    @State private var newSpaceShown = false

    private var trimmedName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var canSave: Bool { !trimmedName.isEmpty && trimmedName != profile.name }
    private var nameRow: String { "profile-name-\(profile.directory)" }
    private var searchRow: String { "profile-search-\(profile.directory)" }

    private func save() {
        guard canSave else { return }
        model.renameProfile(profile.directory, name: trimmedName)
    }

    var body: some View {
        SettingsGroupCard(heading: model.profileLabel(profile.directory), marker: "profile-card-" + profile.directory) {
            SettingsCardRow(first: true, hit: model.highlighted == nameRow,
                            marker: SettingsModel.rowMarker(nameRow)) {
                Text("Profile name").frame(maxWidth: .infinity, alignment: .leading)
                SettingsNameField(label: "Profile name", text: $name) { _ in save() }
                    .labelsHidden()
                    .accessibilityLabel("Profile name for \(profile.name)")
                Button("Save", action: save).disabled(!canSave)
            }.id(nameRow)
            SettingsCardRow(hit: model.highlighted == searchRow, marker: SettingsModel.rowMarker(searchRow)) {
                Text("Default search engine").frame(maxWidth: .infinity, alignment: .leading)
                enginePicker
            }.id(searchRow)
            deletionRow
        }
        .onAppear { model.readSearchEngines(profile.directory) }
        .onChange(of: profile.name) { _, updated in name = updated }
        .sheet(isPresented: $newSpaceShown) {
            SettingsCreateSpaceInProfile(model: model, source: profile.directory)
        }
    }

    private var deletionRow: some View {
        let spaces = model.spacesInProfile(profile.directory)
        return SettingsCardRow {
            VStack(alignment: .leading, spacing: 5) {
                model.profileDeletionState.deletionNotice(for: profile.directory)
                if model.snapshot.profiles.count == 1 {
                    Text("This is the last regular profile.")
                        .font(.caption).foregroundStyle(.secondary)
                        .background(SettingsMarker(id: "profile-delete-last-" + profile.directory))
                }
                if !spaces.isEmpty {
                    let reason = "Spaces in this profile (\(spaces.count)): \(spaces.map(\.title).joined(separator: ", "))"
                    Text(reason)
                        .font(.caption).foregroundStyle(.secondary).lineLimit(3).fixedSize(horizontal: false, vertical: true)
                        .background(SettingsMarker(id: "profile-delete-spaces-" + profile.directory, text: reason))
                    Button("Manage Spaces") { model.navigate(.spaces) }.buttonStyle(.link)
                        .background(SettingsMarker(id: "profile-manage-spaces-" + profile.directory))
                }
                if !model.profilesForNewSpace(profile.directory).isEmpty {
                    Button(spaces.isEmpty ? "New Space…" : "New Space in profile…") { newSpaceShown = true }.buttonStyle(.link)
                        .background(SettingsMarker(id: "profile-new-space-" + profile.directory))
                }
            }.frame(maxWidth: .infinity, alignment: .leading)
            Button("Delete Profile…", role: .destructive) { model.requestProfileDeletion?(profile) }
                .background(SettingsMarker(id: "profile-delete-" + profile.directory))
                .disabled(!model.canDeleteProfile(profile.directory))
                .accessibilityLabel("Delete Profile… \(model.profileLabel(profile.directory))")
        }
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

private struct SettingsCreateSpaceInProfile: View {
    @ObservedObject var model: SettingsModel
    let source: String
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var directory: String?
    @State private var saving = false
    @State private var error: String?

    private var choices: [WorkspaceProfile] { model.profilesForNewSpace(source) }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("New Space in profile").font(.headline)
            SettingsNameField(label: "Space name", text: $name)
                .background(SettingsMarker(id: "profile-space-name"))
            Picker("Profile", selection: $directory) {
                ForEach(choices, id: \.directory) { profile in
                    Text(model.profileLabel(profile.directory)).tag(Optional(profile.directory))
                }
            }
            if let error { Text(error).foregroundStyle(.red) }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Create Space") {
                    guard let directory else { return }
                    saving = true
                    model.createSpace(name, inProfile: directory) { result in
                        saving = false
                        switch result {
                        case .success: dismiss()
                        case .failure(let failure): error = failure.localizedDescription
                        }
                    }
                }
                .keyboardShortcut(.defaultAction)
                .background(SettingsMarker(id: "profile-create-space"))
                .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                          || !choices.contains { $0.directory == directory })
            }
        }
        .disabled(saving)
        .padding(20)
        .frame(width: 360)
        .onChange(of: choices.map(\.directory), initial: true) { _, directories in
            if !directories.contains(where: { $0 == directory }) { directory = directories.first }
        }
    }
}
