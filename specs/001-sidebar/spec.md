# Feature Specification: Sidebar navigation

**Feature Branch**: `docs/sidebar-flow`

**Created**: 2026-12-13

**Status**: Draft

**Input**: Document how people use the existing sidebar in a regular window. Compare the eight U20 A boards with current behavior.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Return to a page (Priority: P1)

I want to find my page and reload the right pane even when the sidebar is narrow.

**Why this priority**: Navigation must work at every width.

**Independent Test**: Open a split and change focus at 164, 173 and 500 pt.

**Acceptance Scenarios**

1. Given two panes, when I select the other segment, its host appears and Reload acts on that pane alone.
2. At 199 pt, when I open More, I can still reload. At 200 pt I can press Reload directly. During loading it becomes Stop.
3. When a tab crashes, I can identify it by its warning and use Reload on the error page in D. When I open an unread tab, its dot disappears.
4. When extensions leave less than 64 pt for the host, all move below the field. After Reset Sidebar Width at 173 pt, More contains both Reload and Toggle Sidebar.

---

### User Story 2 - Keep saved work (Priority: P1)

I want to archive temporary tabs without losing saved destinations.

**Why this priority**: The same position can hold a destructive action or a reversible close.

**Independent Test**: Start with a loaded pin, a favourite and two Today tabs.

**Acceptance Scenarios**

1. When I press − on the pin, the saved row stays. Pressing × on that unloaded pin archives it and removes the pin.
2. When I clear Today, the divider disappears. Undo on the toast or Edit › Undo Clear Tabs within five seconds restores unchanged entries unloaded in order and skips changed ones.
3. When I open a favourite, its icon stays during loading. Muting an audible row changes its speaker.
4. With eight favourites, widths of 164 and 172 pt give two columns. Widths of 173, 178 and 227 pt give three columns. At 228 and 240 pt the grid has four columns. Removing the last tile hides the grid.
5. Hide New Tab with Today empty. Only saved items remain below the name. ⌘T still opens the command bar.
6. On pinning, the rename hint lasts three seconds. Navigating away shows the new host. With audio in a hidden tab, the media heading returns to its source.

---

### User Story 3 - Organize spaces (Priority: P2)

I want to switch projects and fold folders without losing sight of the current tab.

**Why this priority**: Grouping helps as the number of saved pages grows.

**Independent Test**: Use two spaces, one with an empty folder and a nested pin.

**Acceptance Scenarios**

1. When I collapse the folder or the pinned section, the current pin and favourites stay visible. Reopening an empty folder shows No tabs.
2. When I rename the space from its menu, its name changes in place. Selecting another dock cell shows that space’s own favourites.
3. Press a folder and release inside it to toggle. Choose New Folder from + to type a name immediately.
4. Compare the menus on the name and current dock cell. Both list the same actions. Library stays on the left and + on the right.

### Edge Cases

With no tab, show Search or enter URL without page actions. Disable Clear Cache and Clear Cookies without a tab or outside HTTP and HTTPS, including data:, file:, about:blank and chrome:// pages. Disable Delete Space… for the last space. A drag must not toggle a folder.

## Screens

| Screen | User stories | Visible states | Mock |
|---|---|---|---|
| A0 Layout | 1 | Default, minimum, wide, extensions, dark | [mock](mock/index.html#Home) |
| A1 Header | 1 | Thresholds, feedback, loading, menu, disabled | [mock](mock/index.html#Header) |
| A2 Favourites | 2 | Empty, partial, unread, audio, loading, rename | [mock](mock/index.html#Tiles) |
| A3 Rows | 1, 2 | Hover, press, select, close, crash, split, background media | [mock](mock/index.html#Rows) |
| A4 Folders | 3 | Closed, nested, empty, rename, retained tab | [mock](mock/index.html#Folder) |
| A5 Today | 2 | Clear, undo, hidden New Tab, empty | [mock](mock/index.html#Today) |
| A6 Dock | 3 | Sparse, dense, selected, Library, add menu | [mock](mock/index.html#Dock) |
| A7 Space name | 3 | Hover, collapsed, menu, rename | [mock](mock/index.html#Space) |

## Screen decisions

### Owner decisions on 14 December 2026 (design recommendations)

These nine decisions retain current behavior.

| ID | Location | Decision | Requirement |
|---|---|---|---|
| SQ-2 | [Navigate a page › Page controls · 240 pt](mock/index.html#Header)<br>[Navigate a page › Page menu · 240 pt](mock/index.html#More)<br>[Resize the sidebar › Maximum width · 500 pt](mock/index.html#Max) | Keep the 4 pt radius for hover and pressed fills on header buttons. | FR-001 |
| SQ-6 | [Focus a pane › Unloaded split · 240 pt](mock/index.html#Globe)<br>[Manage tabs › Crashed · 240 pt](mock/index.html#Crashed)<br>[Open favourites › Tiles · 240 pt](mock/index.html#Tiles) | For missing images, use a globe on rows and an initial on tiles. Raise text contrast as needed. | FR-003, FR-004 |
| SQ-9 | [Clear Today › New Tab hidden · 240 pt](mock/index.html#Hidden)<br>[Switch spaces › Creation menu · 240 pt](mock/index.html#Plus) | The + menu lists only New Space and New Folder, in that order. Use ⌘T when New Tab is hidden. | FR-007 |
| SQ-11 | [Manage a space › Custom space icon · 240 pt](mock/index.html#Icon)<br>[Manage a space › Space hover · 240 pt](mock/index.html#SpaceHover) | Show the configured icon and a 16 pt control. Keep the name unfilled on hover. | FR-006 |
| SQ-12 | [Switch spaces › Five spaces · 240 pt](mock/index.html#Dock) | Centre the current 24 pt fill between the 32 pt end buttons. | FR-008 |
| SQ-13 | [Manage tabs › Media · 240 pt](mock/index.html#Media) | Keep the media card in A above the dock. | FR-004 |
| SQ-14 | [Clear Today › Today · 240 pt](mock/index.html#Today) | Leave Clear unassigned. | FR-007 |
| SQ-15 | [Organize folders › Closed folder · 240 pt](mock/index.html#Folder)<br>[Organize folders › Nested · 240 pt](mock/index.html#Nested) | Show only the closed and open states in the mock. See the timings below. | FR-006 |
| SQ-16 | [Open favourites › Tile menu · 240 pt](mock/index.html#TileMenu)<br>[Open favourites › Tile rename · 240 pt](mock/index.html#TileRename) | Use the tile menu and edit on the tile. Keep Remove Favorite separate. | FR-005 |

**SQ-2 Why the radius stays at 4 pt**

The docked panel has a 0 pt radius. The header has no rounded background. The first button starts 80 pt from the left, clear of the window corner. No outer corner surrounds the buttons, so the [nested corner rule](../../docs/research/arc-sidebar-layout.md) does not apply. Design withdrew the proposal to subtract the 12 pt top inset from the window radius. U20 uses 6 pt.

Each 24 pt square button starts at the header top, 12 pt below the panel top (36 − 24). Space the centres 28 pt apart, or 32 pt at widths of 232 pt or more. Align More 4 pt from the right. Use 8% on hover and 18% on press. The measured 11 pt radius applies to the URL field, tiles and selected rows. The floating panel also uses 11 pt.

**SQ-15 Folder timings**

A click updates the child rows on release with no dedicated opening or closing animation. U20’s A-Folders board specifies about 120 ms in both directions.

During a drag, hovering over a folder for [600 ms](../../macos/Sources/AraratUI/SidebarDrag.swift#L13) triggers temporary expansion. During that drag, the [child rows](../../macos/Sources/AraratUI/SidebarView.swift#L3547) animate for 220 ms on opening and 140 ms on closing, about 100 ms and 20 ms longer than U20 respectively. Reduce Motion skips both animations.

### Decisions on 13 December 2026

**SQ-3 Favourite columns**

[Resize the sidebar › Default width · 173 pt](mock/index.html#Home)<br>[Resize the sidebar › Three columns · 178 pt](mock/index.html#W178)<br>[Open favourites › First favourite · 173 pt](mock/index.html#One)<br>[Open favourites › Three favourites · 240 pt](mock/index.html#Three)

Use Cra's rule in the [layout measurements](../../docs/research/arc-sidebar-layout.md). The full sidebar width includes both 8 pt side insets. Four tiles at least 47 pt wide need 228 pt in total, including 24 pt of gaps between tiles. The app uses two columns below 228 pt and four columns at 228 pt and wider. Empty slots retain their width and have no visible placeholder. One favourite at 173 pt takes the left 74.5 pt slot. Three at 240 pt take 50 pt each and leave the fourth slot empty. [Product change `91137873`](https://github.com/YosukeIida/ararat/commit/91137873cf79ecc32f09d46ee47dc0d95d1ae3db).

**Change on 2026-12-21** The owner chose two to four columns depending on width. Three columns need 47 × 3 + 8 × 4 = 173 pt. At the default width of 173 pt, one favourite occupies the leftmost 47 pt slot and leaves two slots empty.

**SQ-5 Favourite fill**

[Open favourites › Tile hover · 240 pt](mock/index.html#TileHover)<br>[Open favourites › Tile press · 240 pt](mock/index.html#TilePress)<br>[Open favourites › Favourite open · 240 pt](mock/index.html#TileRead)

Keep the current fill at 8% of the label colour on hover, press and selection. The host in the URL field identifies the open page.

### Settled differences from U20

- **SQ-1 · A0** Decided on 5 December. Start at 173 pt and show 240 separately.
- **SQ-4 · A2** Use the [8 pt gap measured for empty favourites](../../docs/mock-parity.md#review-ledger) instead of U20’s 22 pt and 16 pt icon in a 20 pt box.
- **SQ-7 · A3** U20 shows multiple rows selected. Keep one row selected. Multiple selection is deferred past Phase 5.
- **SQ-10 · A6** Keep the current glyph, other cells as dots. Replace U20’s accent on 60% or 13% white with the approved normal label and 55% or 10% white.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** Allow widths of 164 to 500 pt. New windows and Reset Sidebar Width use 173 pt. Show Toggle Sidebar from 232 pt and Reload from 200 pt. Keep both commands in More. Show shortcut feedback on the visible control, including More for hidden buttons. Use a 4 pt radius on hover and press for header buttons.
- **FR-002** Show the focused host. Move all pinned extensions below the field if the host would have less than 64 pt. Show one segment per pane and highlight only the focused segment.
- **FR-003** Keep favourites per space. Use the most columns from two to four that keep tiles at least 47 pt wide. Use two below 173 pt of full sidebar width, three from 173 pt up to 228 pt and four at 228 pt or wider. Keep empty slots in partial rows. Keep every tile 47 pt tall and leave 8 pt between tiles and at each side. Use the same 8% label colour fill in every state without a selection border. Hide the grid when empty. Retain the icon during loading and mark unread, playing and muted items. Show an initial when the tile has no image.
- **FR-004** Select one row. Replace the icon with a spinner during loading or a warning on crash. Mark title changes only on loaded tabs outside the current view. Clear the mark on display. A speaker click toggles mute. Crashed and unloaded rows start at 45% opacity with a text contrast floor. For background playback, show the media card above the dock with source, playback, mute, picture in picture and hide controls. Use a globe for a row without an image.
- **FR-005** On hover offer Close Tab for a loaded pin and Archive Tab for an unloaded pin or Today tab. Show the close shortcut only for the current tab. Closing a loaded pin preserves its saved destination. Folder and split rows omit this button. Keep Close Tab separate from Remove Favorite in the favourite menu. Rename… edits the name on the tile. Show Double-click to rename for three seconds after pinning and an 11 pt host away from home.
- **FR-006** Toggle folders on release. Keep the active pin and its parent folders at their original depths through collapsed groups. Rename folders and spaces from their menus. Open new folders in rename mode. Show or hide child rows without animation on click. Show the configured space icon and a 16 pt disclosure control. Leave the name row unfilled on hover.
- **FR-007** Show Clear and the divider only with Today entries. Archive them together and offer Undo for five seconds. Place New Tab first unless hidden in Appearance. Keep ⌘T available. Leave Clear without a default shortcut. List only New Space and New Folder in that order under +.
- **FR-008** Keep the active space identifiable when other cells become dots. Offer the same space menu on the name and dock cell. Keep Library and the creation menu at opposite ends. Centre the 24 pt cell fill vertically between the 32 pt end buttons.

### Key Entities

A space owns favourites, pinned rows and Today entries. Folders nest saved rows. A split groups panes in one row. A pin remembers its destination after its live page closes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** At 164, 173, 199, 200, 231, 232 and 500 pt, reload the already focused pane in at most two clicks without changing its neighbour.
- **SC-002** After clearing two Today entries and undoing within five seconds, recover both in order with zero lost pins or favourites.
- **SC-003** At 240 pt with twelve spaces, only the current cell keeps a letter. The other eleven show dots. The active pin remains visible in a closed folder. Hover shows − for Close Tab and × for Archive Tab.

## Assumptions

Use a regular window, default shortcuts and a profile with no pending downloads. The history deletion failure banner belongs to B with History. The destination pages, private windows, settings, command bar, Library contents and window gestures belong to other flows. Each example starts with its own data. Use Play on the map to switch examples. Arrows represent actions within an example. Compare [architecture §7](../../docs/architecture.md) and [parity observations](../../docs/mock-parity.md).
