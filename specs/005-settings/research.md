# Settings decisions

[日本語](research.ja.md) · [Plan](plan.md) · [Specification](spec.md)

The owner approved these choices on 2026-12-14. The implementation references below are in `macos/Sources/AraratUI` at `68143692`. Keep [U20 comparisons](../../docs/mock-parity.md) and the earlier evidence in the specification as historical observations.

| Decision | Behavior and reason | Evidence |
| --- | --- | --- |
| SQ-1 | [Make Default](mock/index.html#General) disappears once the status confirms the choice. Repeating the action would have no effect. | SettingsGeneral.swift |
| SQ-2 | [Air Traffic Control](mock/index.html#Air) describes routing in the present tense because external links already follow the rules. | SettingsModel.swift, SettingsPane.swift |
| SQ-3 | [Clear…](mock/index.html#ConfirmSite) names the site and defaults to Cancel. Clearing can sign the user out. Reset permissions remains immediate. | SettingsWebsites.swift, SettingsModel.swift, SettingsWindow.swift |
| SQ-4 | Only [confirmation](mock/index.html#DeleteSpace) lists favorites with pinned and Today tabs. It explains what moves to Archive before deletion. | SettingsWindow.swift |
| SQ-5 | [Detail](mock/index.html#FilteredDetail) and [Add](mock/index.html#Add) take one temporary Back step. Opening clears Forward. Returning through the editor preserves the list filter and prevents history from reopening saved input. | SettingsModel.swift, SettingsPasswords.swift |
| SQ-6 | [Setup](mock/index.html#Create) needs relay origin, generation and operator public key. Omit scope selection, server changes and switching off because the pane offers none of them. | SyncSettingsPane.swift |
| SQ-7 | [Install](mock/index.html#EmptyExtensions) starts a single operation. Disable install buttons while one runs. A switch would suggest reversible enablement. | SettingsExtensions.swift, SettingsModel.swift |
| SQ-8 | [Passwords](mock/index.html#Passwords) shares the 56 pt key heading and [toolbar title](mock/index.html#SavedScrolled) so the pane stays identifiable on scroll. | SettingsPane.swift, SettingsWindow.swift |

[Architecture §7](../../docs/architecture.md) still describes 13 visible panes and no Sync page. The U20 summary places Sync in phase 8. SettingsPane.swift registers Sync with a page and search rows, bringing the total to 14. The mock shows both ends of the heading fade. It uses desktop dimensions such as 26 pt rail rows and represents system controls with CSS.

## Shared window measurements

[SettingsPane.swift](../../macos/Sources/AraratUI/SettingsPane.swift) supplies the 14 built entries. [SettingsWindow.swift](../../macos/Sources/AraratUI/SettingsWindow.swift) sets the pane row height to 26 pt, the selection radius to 6 pt and the About title to 26 pt bold. Its other headings use SwiftUI `.title.bold()`. On the test Mac, ImageRenderer measured “Settings Appearance Passwords” at 333 × 26 pt with that style and with 22 pt system bold. The 21 and 23 pt samples measured 319 × 25 and 348 × 27 pt. The offline mock uses 22 pt for this style. Recheck the mapping when the system typography changes.

[Command bar](../004-command-overlay/mock/index.html#Settings) and [Settings](mock/index.html#Space) share the frame and controls. The command example shows just the space name and profile. The [command example](../004-command-overlay/mock/index.html#Ready) and the [Settings example](mock/index.html#Ready) use the same About cards.
