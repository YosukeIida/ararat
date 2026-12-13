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
4. With eight favourites, resizing to 164, 173 and 240 pt gives two, three and four columns respectively. Removing the last tile hides the grid.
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

## Screen questions

These questions concern how to depict differences. Keep recorded decisions unless the owner revises them.

| ID | Screen | Question | Drawn guess | FR / user story |
|---|---|---|---|---|
| SQ-2 | A1 | Keep U20’s right-aligned controls and 6 pt corners? | Start at x 80, step by 28 or 32, use radius 4 and anchor More to the right. Hover and press use 8% and 18%. | FR-001 |
| SQ-3 | A2 | Keep two columns at 178 pt and four slots for three tiles at 240 pt? | Use three columns in both cases. A single tile fills the width. | FR-003 |
| SQ-5 | A2 | Show U20’s selected border and different tile fills? | Use the current uniform 8% label fill. Identify the open page by its host. | FR-003 |
| SQ-6 | A3 | Keep the board’s initial when a row lacks an icon and fixed 45% text? | Use a globe for rows, initials for tiles and raise text contrast as needed. | FR-004 |
| SQ-9 | A5, A6 | Does + open a tab as A5 says? | Show New Space then New Folder. Use ⌘T when New Tab is hidden. | FR-007 |
| SQ-11 | A7 | Omit space icons and use a 14 pt chevron as in U20? | Show the configured icon and a 16 pt control. Keep the name unfilled on hover. | FR-006 |
| SQ-12 | A6 | Keep U20’s 28 pt dock cells? | Centre the current 24 pt fill between the 32 pt end buttons. | FR-008 |
| SQ-13 | A3 | Include the media card absent from U20 in A or B? | Show it above the dock in A. | FR-004 |
| SQ-14 | A5 | Adopt the reference shortcut for Clear? | Leave Clear unassigned. | FR-007 |
| SQ-15 | A4 | Specify the board’s 120 ms folder motion? | Show the before and after states only. | FR-006 |
| SQ-16 | A2 | How should favourites close and rename? | Use the tile menu and edit on the tile. Keep Remove Favorite separate. | FR-005 |

### Settled differences from U20

- **SQ-1 · A0** Decided on 5 December. Start at 173 pt and show 240 separately.
- **SQ-4 · A2** Use the [8 pt gap measured for empty favourites](../../docs/mock-parity.md#review-ledger) instead of U20’s 22 pt and 16 pt icon in a 20 pt box.
- **SQ-7 · A3** U20 shows multiple rows selected. Keep one row selected. Multiple selection is deferred past Phase 5.
- **SQ-10 · A6** Keep the current glyph, other cells as dots. Replace U20’s accent on 60% or 13% white with the approved normal label and 55% or 10% white.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** Allow widths of 164 to 500 pt. New windows and Reset Sidebar Width use 173 pt. Show Toggle Sidebar from 232 pt and Reload from 200 pt. Keep both commands in More. Show shortcut feedback on the visible control, including More for hidden buttons.
- **FR-002** Show the focused host. Move all pinned extensions below the field if the host would have less than 64 pt. Show one segment per pane and highlight only the focused segment.
- **FR-003** Keep favourites per space in up to two columns at 164 pt, three at 173 pt and four at 240 pt. Hide the grid when empty. Retain the icon during loading and mark unread, playing and muted items.
- **FR-004** Select one row. Replace the icon with a spinner during loading or a warning on crash. Mark title changes only on loaded tabs outside the current view. Clear the mark on display. A speaker click toggles mute. Crashed and unloaded rows start at 45% opacity with a text contrast floor. For background playback, show the media card above the dock with source, playback, mute, picture in picture and hide controls.
- **FR-005** On hover offer Close Tab for a loaded pin and Archive Tab for an unloaded pin or Today tab. Show the close shortcut only for the current tab. Closing a loaded pin preserves its saved destination. Folder and split rows omit this button. Use the favourite menu for Close Tab or Rename…. Show Double-click to rename for three seconds after pinning and an 11 pt host away from home.
- **FR-006** Toggle folders on release. Keep the active pin and its parent folders at their original depths through collapsed groups. Rename folders and spaces from their menus. Open new folders in rename mode.
- **FR-007** Show Clear and the divider only with Today entries. Archive them together and offer Undo for five seconds. Place New Tab first unless hidden in Appearance. Keep ⌘T available.
- **FR-008** Keep the active space identifiable when other cells become dots. Offer the same space menu on the name and dock cell. Keep Library and the creation menu at opposite ends.

### Key Entities

A space owns favourites, pinned rows and Today entries. Folders nest saved rows. A split groups panes in one row. A pin remembers its destination after its live page closes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** At 164, 173, 199, 200, 231, 232 and 500 pt, reload the already focused pane in at most two clicks without changing its neighbour.
- **SC-002** After clearing two Today entries and undoing within five seconds, recover both in order with zero lost pins or favourites.
- **SC-003** At 240 pt with twelve spaces, only the current cell keeps a letter. The other eleven show dots. The active pin remains visible in a closed folder. Hover shows − for Close Tab and × for Archive Tab.

## Assumptions

Use a regular window, default shortcuts and a profile with no pending downloads. The history deletion failure banner belongs to B with History. The destination pages, private windows, settings, command bar, Library contents and window gestures belong to other flows. Each example starts with its own data. Use Play on the map to switch examples. Arrows represent actions within an example. Compare [architecture §7](../../docs/architecture.md) and [parity observations](../../docs/mock-parity.md).
