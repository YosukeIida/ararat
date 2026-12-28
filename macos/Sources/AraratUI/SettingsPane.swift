import AraratKit
import Foundation

/// The keys the rail's search field acts on: the result list's selection moves with the arrows
/// and Return opens the selected result (D7). The field's key handling and the screen check both
/// call `SettingsModel.handleSearchKey`, so a check exercises the path the window uses.
public enum SettingsSearchKey: Sendable {
    case up, down
    case `return`
}

/// The panes the boards draw, in their draw order. A built pane's raw value names its screen check
/// (`--ararat-screen=settings-tabs`), which is why Air Traffic Control is `air-traffic`.
enum SettingsPaneID: String, CaseIterable {
    case general, appearance, websites, tabs, shortcuts
    case airTraffic = "air-traffic"
    case spaces, profiles
    case littleWindow = "little-window"
    case passwords, privacy, extensions, sync, about
}

/// One pane in the settings rail. The registry below is the single list that drives the rail,
/// its order and the search index (D1): a pane is a row there, a page to open, its header copy
/// and the rows the search covers. `page` is nil for a pane the boards draw before its content
/// exists; the rail shows only panes with a page, so no empty pane ever appears, and a later
/// unit makes one built by naming its page and adding its view to the detail switch.
struct SettingsPane: Identifiable {
    let id: SettingsPaneID
    let title: String
    let icon: String
    /// The one line under the header's title. Empty until the pane's unit supplies its copy.
    let subtitle: String
    let page: SettingsModel.Page?
    let rows: @MainActor (SettingsModel) -> [SettingsModel.Row]
    var built: Bool { page != nil }
    var startsRailGroup: Bool { [.tabs, .passwords, .about].contains(id) }
}

extension SettingsPane {
    @MainActor
    var railMarker: String { SettingsModel.railMarker(id) }
    @MainActor
    var groupMarker: String { SettingsModel.groupMarker(id) }
}

@MainActor
enum SettingsRegistry {
    static let panes: [SettingsPane] = [
        SettingsPane(id: .general, title: "General", icon: "gearshape",
                     subtitle: "The browser, what opens at launch, and downloads.",
                     page: .general, rows: generalRows),
        SettingsPane(id: .appearance, title: "Appearance", icon: "paintpalette", subtitle: "How the window looks.",
                     page: .appearance, rows: appearanceRows),
        SettingsPane(id: .websites, title: "Websites", icon: "globe",
                     subtitle: "What sites may do, and the sites with their own rules.",
                     page: .websites, rows: websitesRows),
        SettingsPane(id: .tabs, title: "Tabs", icon: "square.on.square", subtitle: "Make room for your tabs.",
                     page: .tabs, rows: tabsRows),
        SettingsPane(id: .shortcuts, title: "Shortcuts", icon: "keyboard",
                     subtitle: "Use the keyboard to move around Ararat.", page: .shortcuts, rows: shortcutsRows),
        SettingsPane(id: .airTraffic, title: "Air Traffic Control", icon: "paperplane",
                     subtitle: SettingsModel.airTrafficSubtitle, page: .airTraffic, rows: airTrafficRows),
        SettingsPane(id: .spaces, title: "Spaces", icon: "square.grid.2x2", subtitle: "Keep related tabs together.",
                     page: .spaces, rows: spacesRows),
        SettingsPane(id: .profiles, title: "Profiles", icon: "person.crop.circle",
                     subtitle: "Names and default search engines.",
                     page: .profiles, rows: profileRows),
        SettingsPane(id: .littleWindow, title: "Little Window", icon: "rectangle.inset.filled",
                     subtitle: "A small window for links from other apps.", page: .littleWindow, rows: littleWindowRows),
        SettingsPane(id: .passwords, title: "Passwords", icon: "key", subtitle: "Saved sign-ins.", page: .passwords, rows: { model in
                         var rows: [SettingsModel.Row] = [
                             .init(id: "password-manager", pane: .passwords, title: "Use Ararat’s password manager", subtitle: ""),
                             .init(id: "password-save", pane: .passwords, title: "Offer to save passwords", subtitle: ""),
                         ]
                         if model.passwords.showsFillAuthentication {
                             rows.append(.init(id: "password-fill", pane: .passwords, title: "Fill passwords",
                                               subtitle: "Touch ID is asked before filling"))
                         }
                         return rows
                     }),
        SettingsPane(id: .privacy, title: "Privacy", icon: "hand.raised",
                     subtitle: "What Ararat keeps and what sites can see.", page: .privacy, rows: privacyRows),
        SettingsPane(id: .extensions, title: "Extensions", icon: "puzzlepiece.extension",
                     subtitle: "Added and managed per profile.", page: .extensions, rows: extensionsRows),
        SettingsPane(id: .sync, title: "Sync", icon: "arrow.triangle.2.circlepath",
                     subtitle: "Share your workspace across Macs.", page: .sync, rows: { _ in
            [
                .init(id: "sync-create", pane: .sync, title: "Create a sync group", subtitle: ""),
                .init(id: "sync-join", pane: .sync, title: "Join a sync group", subtitle: "Pair with another Mac"),
            ]
        }),
        SettingsPane(id: .about, title: "About", icon: "info.circle", subtitle: "Version and updates.", page: .about, rows: aboutRows),
    ]

    private static let byID = Dictionary(uniqueKeysWithValues: panes.map { ($0.id, $0) })

    static var built: [SettingsPane] { panes.filter(\.built) }

    static func pane(_ id: SettingsPaneID) -> SettingsPane? { byID[id] }
    static func pane(id: String) -> SettingsPane? { SettingsPaneID(rawValue: id).flatMap(pane) }
    /// The pane a page belongs to. Every `Page` case maps to a pane in the registry (the space
    /// pages map to Spaces), so this cannot miss.
    static func pane(page: SettingsModel.Page) -> SettingsPane { byID[page.paneID]! }

    /// The search index: every built pane's rows, in the rail's order.
    static func rows(_ model: SettingsModel) -> [SettingsModel.Row] { built.flatMap { $0.rows(model) } }

    static func aboutRows(_: SettingsModel) -> [SettingsModel.Row] {
        [SettingsModel.Row(id: "about-updates", pane: .about, title: "Check for Updates", subtitle: "Version"),
         SettingsModel.Row(id: "about-automatic", pane: .about, title: "Check for updates automatically", subtitle: ""),
         SettingsModel.Row(id: "about-licence", pane: .about, title: "Licence", subtitle: "GNU General Public License v3.0"),
         SettingsModel.Row(id: "about-source", pane: .about, title: "Source code", subtitle: "Corresponding Source"),
         SettingsModel.Row(id: "about-acknowledgements", pane: .about, title: "Acknowledgements", subtitle: "Chromium, Ardia, Cra and other open-source software")]
    }

    static func profileRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        model.snapshot.profiles.flatMap { profile in
            [SettingsModel.Row(id: "profile-name-\(profile.directory)", pane: .profiles,
                               title: "Profile name", subtitle: profile.name),
             SettingsModel.Row(id: "profile-search-\(profile.directory)", pane: .profiles,
                               title: "Default search engine", subtitle: profile.name)]
        }
    }

    static let arcImportRow = SettingsModel.Row(
        id: SettingsModel.arcImportRowID, pane: .general, title: "Import from Arc",
        subtitle: "Bring your spaces, pinned and unpinned tabs, folders, favourites, and profile names."
    )

    static func generalRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        var rows = [SettingsModel.Row(id: SettingsModel.defaultBrowserRowID, pane: .general,
                           title: "Default browser",
                           subtitle: model.defaultBrowserIsDefault
                               ? "Ararat is your default browser"
                               : "Ararat opens links from other apps"),
         SettingsModel.Row(id: SettingsModel.startupRowID, pane: .general,
                           title: "When Ararat opens",
                           subtitle: model.startupLabel),
         SettingsModel.Row(id: SettingsModel.warnBeforeQuittingRowID, pane: .general,
                           title: "Warn before quitting",
                           subtitle: model.warnBeforeQuitting ? "On" : "Off"),
         SettingsModel.Row(id: SettingsModel.searchSuggestionsRowID, pane: .general,
                           title: "Show search suggestions",
                           subtitle: model.searchSuggestionsEnabled ? "On" : "Off")]
        if model.importFromArc != nil {
            rows.append(arcImportRow)
        }
        rows += [SettingsModel.Row(id: PeekLinkPreferences.shiftClick, pane: .general,
                           title: "Open links in Peek with Shift-click", subtitle: ""),
         SettingsModel.Row(id: PeekLinkPreferences.automatic, pane: .general,
                           title: "Open cross-site links in Peek", subtitle: "Links from pinned tabs and Favorites."),
         SettingsModel.Row(id: SettingsModel.downloadsFolderRowID, pane: .general,
                           title: "Save downloads to",
                           subtitle: model.downloadFolderName),
         SettingsModel.Row(id: SettingsModel.downloadsAskRowID, pane: .general,
                           title: "Ask where to save each file",
                           subtitle: model.downloads.askWhereToSave ? "On" : "Off")]
        return rows
    }

    static func tabsRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        [SettingsModel.Row(id: "width", pane: .tabs, title: "Sidebar width",
                           subtitle: "Reset the sidebar to its default width of \(Int(SidebarMetrics.defaultWidth)) pt."),
         SettingsModel.Row(id: "archive-after", pane: .tabs, title: "Archive Today's tabs after",
                           subtitle: model.archiveSubtitle)]
    }

    /// U27k: the board's rows whose behaviour exists, in its order — the Theme card, the Look
    /// link, then the Sidebar card. Page zoom (an engine API) has no row; a placeholder would be
    /// a dead control.
    static func appearanceRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        [SettingsModel.Row(id: SettingsModel.themeRowId, pane: .appearance, title: "Theme",
                           subtitle: "Pages and settings follow it; a space’s Look can override the sidebar · " + model.theme.label),
         SettingsModel.Row(id: SettingsModel.lookRowId, pane: .appearance, title: "Look",
                           subtitle: "Customize each space in Spaces"),
         SettingsModel.Row(id: SettingsModel.newTabRowId, pane: .appearance, title: "New Tab row",
                           subtitle: "Show “New Tab” under Today"),
         SettingsModel.Row(id: SettingsModel.tooltipsRowId, pane: .appearance, title: "Tooltips",
                           subtitle: "Show a row’s full title on hover")]
    }

    static func shortcutsRows(_ model: SettingsModel) -> [SettingsModel.Row] { model.shortcuts }

    /// U27w: the eight defaults ("For every site"), then each site Chromium lists with its own
    /// settings, so the search reaches both and Return opens the site's page.
    static func websitesRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        var rows = SitePermissionKind.allCases.map { kind in
            SettingsModel.Row(id: SettingsModel.websiteRowID(kind), pane: .websites, title: kind.title,
                              subtitle: "For every site · " + model.siteDefaults.value(for: kind).label)
        }
        rows.append(.init(id: SettingsModel.spotifyID, pane: .websites,
                          title: SettingsModel.spotifyTitle, subtitle: SettingsModel.spotifyDetail))
        rows.append(.init(id: SettingsModel.playbackClearID, pane: .websites,
                          title: SettingsModel.playbackClearTitle, subtitle: "All profiles in this app"))
        rows += model.siteRows.map { row in
            SettingsModel.Row(id: "website-site-\(row.id)", pane: .site(row.origin, row.profile),
                              title: row.display,
                              subtitle: model.siteSummary(row))
        }
        return rows
    }

    static func airTrafficRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        [SettingsModel.Row(id: SettingsModel.airTrafficCardId, pane: .airTraffic, title: "Air Traffic Control",
                           subtitle: SettingsModel.airTrafficSubtitle)]
    }

    /// U27x: the profile row, then one result per extension of the chosen profile, so the search
    /// reaches an extension and Return opens the pane on its row.
    static func extensionsRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        var rows = [SettingsModel.Row(id: SettingsModel.extensionsProfileRowID, pane: .extensions,
                                      title: "Profile",
                                      subtitle: "Extensions are installed per profile · " + model.profileDisplayName(model.extensionProfile))]
        rows += model.extensions.map { row in
            SettingsModel.Row(id: SettingsModel.extensionRowID(row.id), pane: .extensions,
                              title: row.name, subtitle: row.summary)
        }
        return rows
    }

    /// U27p: the Privacy pane's four rows, in the board's order — Clear browsing data, the two
    /// cookie controls, and Keep history for. The board's Protection card (ads and dangerous
    /// sites) has no row: those two wait for the owner (§14).
    static func privacyRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        [SettingsModel.Row(id: SettingsModel.privacyClearRowID, pane: .privacy,
                           title: "Clear browsing data", subtitle: "History, cookies, cache"),
         SettingsModel.Row(id: SettingsModel.privacyCookiesRowID, pane: .privacy,
                           title: "Third-party cookies",
                           subtitle: "For every site · " + model.privacy.thirdPartyCookies.label),
         SettingsModel.Row(id: SettingsModel.privacyGPCRowID, pane: .privacy,
                           title: "Ask sites not to sell or share my data",
                           subtitle: "Sends Global Privacy Control · " + (model.privacy.globalPrivacyControl ? "On" : "Off")),
         SettingsModel.Row(id: SettingsModel.privacyHistoryRowID, pane: .privacy,
                           title: "Keep history for",
                           subtitle: model.privacy.historyRetention.label)]
    }

    /// U27i: the Little Window pane's five rows — the ATC link, the global shortcut and the
    /// three destinations/switches the board groups in one card.
    static func littleWindowRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        [SettingsModel.Row(id: SettingsModel.littleWindowLinkRowId, pane: .littleWindow,
                           title: "Which links open in a Little Window",
                           subtitle: "Set in Air Traffic Control: its default destination and routes"),
         SettingsModel.Row(id: SettingsModel.littleWindowShortcutRowId, pane: .littleWindow,
                           title: "Open a Little Window from any app",
                           subtitle: "A shortcut that works while Ararat is in the background"),
         SettingsModel.Row(id: SettingsModel.littleWindowOpenInRowId, pane: .littleWindow,
                           title: "“Open in” button sends the page to",
                           subtitle: "Most Recent Space, or one space by name · " + model.littleWindowOpenInLabel),
         SettingsModel.Row(id: SettingsModel.littleWindowCloseAfterRowId, pane: .littleWindow,
                           title: "Close the Little Window after opening in a space",
                           subtitle: ""),
         SettingsModel.Row(id: SettingsModel.littleWindowRememberRowId, pane: .littleWindow,
                           title: "Remember its size and place",
                           subtitle: "")]
    }

    /// The Spaces pane's own rows, then each space's page rows: the rail groups all of them
    /// under Spaces, and a page row's title reads "row — space" in the results.
    static func spacesRows(_ model: SettingsModel) -> [SettingsModel.Row] {
        var rows: [SettingsModel.Row] = [
            SettingsModel.Row(id: SettingsModel.spaceScrollDirectionCardId, pane: .spaces,
                              title: "Scroll sideways to switch spaces",
                              subtitle: "Natural or Reversed · " + model.spaceScrollDirectionLabel),
        ]
        for space in model.snapshot.spaces {
            rows.append(SettingsModel.Row(id: space.id, pane: .spaces, title: space.title,
                                          subtitle: "\(model.tabCountLabel(space)) · \(model.profileDisplayName(space.profileName))"))
            rows += [
                SettingsModel.Row(id: "name", pane: .space(space.id), title: "Name",
                                  subtitle: "\(space.title) · This space"),
                SettingsModel.Row(id: "icon", pane: .space(space.id), title: "Icon",
                                  subtitle: "Choose one character · \(space.title) · This space"),
                SettingsModel.Row(id: "look", pane: .space(space.id), title: "Look",
                                  subtitle: "Colour and texture · \(space.title) · This space"),
                SettingsModel.Row(id: "profile", pane: .space(space.id), title: "Profile",
                                  subtitle: "Read-only · \(space.title) · This space · \(model.profileDisplayName(space.profileName))"),
                SettingsModel.Row(id: "delete", pane: .space(space.id), title: "Delete Space",
                                  subtitle: "\(space.title) · " + (model.snapshot.spaces.count == 1
                                      ? "The last space cannot be deleted."
                                      : "Move pinned and Today tabs to the Archive.")),
            ]
        }
        return rows
    }
}

extension SettingsModel.Page {
    var paneID: SettingsPaneID {
        switch self {
        case .general: .general
        case .websites, .site: .websites
        case .tabs: .tabs
        case .shortcuts: .shortcuts
        case .airTraffic: .airTraffic
        case .appearance: .appearance
        case .littleWindow: .littleWindow
        case .passwords: .passwords
        case .privacy: .privacy
        case .extensions: .extensions
        case .profiles: .profiles
        case .sync: .sync
        case .about: .about
        case .spaces, .space: .spaces
        }
    }

    /// Tells two panes' rows with the same id apart (every space page has a "name" row).
    var searchKey: String {
        if case .space(let id) = self { return "space-" + id }
        if case .site(let origin, let profile) = self { return "site-" + origin + "|" + profile }
        return paneID.rawValue
    }
}
