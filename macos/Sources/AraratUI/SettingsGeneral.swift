import AraratKit
import SwiftUI

struct SettingsGeneralSection: View {
    @ObservedObject var model: SettingsModel
    @AppStorage(PeekLinkPreferences.shiftClick) private var shiftClickPeek = true
    @AppStorage(PeekLinkPreferences.automatic) private var automaticPeek = true

    var body: some View {
        VStack(spacing: SettingsMetrics.cardGap) {
            SettingsGroupCard {
                SettingsCardRow(first: true, hit: model.highlighted == SettingsModel.defaultBrowserRowID,
                                marker: SettingsModel.rowMarker(SettingsModel.defaultBrowserRowID)) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Default browser")
                        if model.defaultBrowserIsDefault {
                            // The status face: the row says what is true now, and offers no
                            // button, because going back to another browser is System Settings'
                            // job.
                            Text("Ararat is your default browser").font(.caption).foregroundStyle(.secondary)
                                .background(SettingsMarker(id: SettingsModel.defaultBrowserStatusMarker))
                        } else {
                            Text("Ararat opens links from other apps").font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    if !model.defaultBrowserIsDefault {
                        Button("Make Default") { model.makeDefaultBrowser() }
                            .background(SettingsMarker(id: SettingsModel.makeDefaultButtonMarker))
                    }
                }.id(SettingsModel.defaultBrowserRowID)
            }
            SettingsGroupCard {
                SettingsCardRow(first: true, hit: model.highlighted == SettingsModel.startupRowID,
                                marker: SettingsModel.rowMarker(SettingsModel.startupRowID)) {
                    SettingsRowLabel(title: "When Ararat opens", subtitle: "")
                    Menu {
                        ForEach([StartupBehavior.restoreWindows, .newWindow], id: \.self) { value in
                            Button(SettingsModel.startupLabel(value)) { model.setStartup(value) }
                        }
                    } label: {
                        Text(model.startupLabel).frame(width: 170, alignment: .center)
                    }
                    .menuIndicator(.visible).fixedSize().frame(width: 194)
                    .accessibilityLabel("When Ararat opens")
                    .accessibilityValue(model.startupLabel)
                    .background(SettingsMarker(id: SettingsModel.startupMenuMarker))
                }.id(SettingsModel.startupRowID)
                SettingsCardRow(hit: model.highlighted == SettingsModel.warnBeforeQuittingRowID,
                                marker: SettingsModel.rowMarker(SettingsModel.warnBeforeQuittingRowID)) {
                    Text("Warn before quitting").frame(maxWidth: .infinity, alignment: .leading)
                    Toggle("Warn before quitting", isOn: Binding(
                        get: { model.warnBeforeQuitting }, set: model.setWarnBeforeQuitting
                    ))
                    .toggleStyle(.switch).labelsHidden().fixedSize()
                }.id(SettingsModel.warnBeforeQuittingRowID)
            }
            SettingsGroupCard {
                SettingsCardRow(first: true, hit: model.highlighted == SettingsModel.searchSuggestionsRowID,
                                marker: SettingsModel.rowMarker(SettingsModel.searchSuggestionsRowID)) {
                    SettingsRowLabel(title: "Show search suggestions", subtitle: "Sends typed searches to your default search engine.")
                    Toggle("Show search suggestions", isOn: Binding(
                        get: { model.searchSuggestionsEnabled }, set: model.setSearchSuggestionsEnabled
                    ))
                    .toggleStyle(.switch).labelsHidden().fixedSize()
                }.id(SettingsModel.searchSuggestionsRowID)
            }
            if let action = model.importFromArc {
                SettingsGroupCard {
                    SettingsCardRow(first: true, hit: model.highlighted == SettingsModel.arcImportRowID,
                                    marker: SettingsModel.rowMarker(SettingsModel.arcImportRowID)) {
                        SettingsRowLabel(title: SettingsRegistry.arcImportRow.title,
                                         subtitle: SettingsRegistry.arcImportRow.subtitle)
                        Button("Import…", action: action)
                            .background(SettingsMarker(id: OnboardingCommandStore.commandID))
                    }.id(SettingsModel.arcImportRowID)
                }
            }
            SettingsGroupCard(heading: "Links") {
                SettingsCardRow(first: true, hit: model.highlighted == PeekLinkPreferences.shiftClick,
                                marker: SettingsModel.rowMarker(PeekLinkPreferences.shiftClick)) {
                    Text("Open links in Peek with Shift-click").frame(maxWidth: .infinity, alignment: .leading)
                    Toggle("Open links in Peek with Shift-click", isOn: $shiftClickPeek)
                        .toggleStyle(.switch).labelsHidden().fixedSize()
                }.id(PeekLinkPreferences.shiftClick)
                SettingsCardRow(hit: model.highlighted == PeekLinkPreferences.automatic,
                                marker: SettingsModel.rowMarker(PeekLinkPreferences.automatic)) {
                    SettingsRowLabel(title: "Open cross-site links in Peek",
                                     subtitle: "Links from pinned tabs and Favorites.")
                    Toggle("Open cross-site links in Peek", isOn: $automaticPeek)
                        .toggleStyle(.switch).labelsHidden().fixedSize()
                }.id(PeekLinkPreferences.automatic)
            }
            SettingsGroupCard(heading: "Downloads", marker: SettingsModel.rowMarker("downloads-card")) {
                SettingsCardRow(first: true, hit: model.highlighted == SettingsModel.downloadsFolderRowID,
                                marker: SettingsModel.rowMarker(SettingsModel.downloadsFolderRowID)) {
                    HStack(spacing: 8) {
                        // The folder's own icon, as the board draws it: a folder for a chosen
                        // folder, the Downloads glyph for Chromium's default.
                        Image(systemName: model.downloads.directory.isEmpty ? "arrow.down.circle" : "folder")
                            .foregroundStyle(.secondary)
                        Text(model.downloadFolderName).lineLimit(1).truncationMode(.middle)
                            .background(SettingsMarker(id: SettingsModel.downloadsFolderMarker))
                        Spacer(minLength: 12)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    Button("Choose…") { model.chooseDownloadFolder?() }
                        .background(SettingsMarker(id: SettingsModel.downloadsChooseButtonMarker))
                }.id(SettingsModel.downloadsFolderRowID)
                SettingsCardRow(hit: model.highlighted == SettingsModel.downloadsAskRowID,
                                marker: SettingsModel.rowMarker(SettingsModel.downloadsAskRowID)) {
                    SettingsRowLabel(title: "Ask where to save each file",
                                     subtitle: "Private windows always save to the folder above.")
                    Toggle("Ask where to save each file",
                           isOn: Binding(get: { model.downloads.askWhereToSave }, set: model.setAskWhereToSave))
                        .toggleStyle(.switch).labelsHidden().fixedSize()
                        .background(SettingsMarker(id: SettingsModel.downloadsAskSwitchMarker))
                }.id(SettingsModel.downloadsAskRowID)
            }
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }
}
