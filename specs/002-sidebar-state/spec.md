# Feature Specification: Sidebar states and windows

**Feature Branch**: `docs/sidebar-state-flow`

**Created**: 2026-12-13

**Status**: Draft

**Input**: Compare the 19 U20 B boards and 21 review rows with regular browser windows.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Keep the page in view (Priority: P1)

I want to use the full window and still reach my tabs. Test with a selected page and an empty selection.

1. Resize a new sidebar from 173 to 164 and 500 pt. Check Reload at 200 and Toggle Sidebar at 232. Deactivate the window. Only the lights lose colour.
2. Hide with ⌘S. Rest at the left edge, track a menu and move away. The panel covers the page, stays through menu tracking and then leaves without resizing the page.
3. Enter and leave browser fullscreen, then repeat with page fullscreen. Only the browser permits edge reveal. Check restoration in each case.
4. With no selection hide the sidebar. Check the persistent panel and both hints. Unbind one command and check only the other remains.

### User Story 2 - Arrange work (Priority: P1)

I want to know where a tab will land before releasing it. Test with two spaces in one profile and a third in another.

1. Drag a Today row across two folder levels. Pause over a closed folder, leave it and repeat to drop inside. Check the line, refolding and final order.
2. Try a favourite slot and both dock destinations. Only the other profile refuses. Escape leaves the original row in place.
3. Drop on a page half, focus each pane and drag the divider. Check the host, segment and ring together. Convert to vertical, add a pane and borrow one in another window. Reactivate the first window to reclaim it.
4. Open row, folder and dock menus. Cancel a folder deletion and check the folder survives. Hold shortcut keys over a tooltip and check that opening a menu hides it.
5. Swipe forward, reverse and release. Repeat past halfway at rest. Check the saved selection and favourites on arrival. Pull past the last space, cancel and reopen from +. Submit a name, retry a failure and check the new space.

### User Story 3 - Recover or remove records (Priority: P2)

I need to distinguish a missing result from a failed deletion. Test with two windows of the same profile and one of another.

1. Open Library, filter by title and URL, miss and clear the query. Restore a row. Verify its space and selection. Cancel Clear Archive… once, then confirm and check the empty list.
2. Fail a history deletion. Check both affected windows during retry and after success. Dismiss another failure, retry automatically and then cause a new failure. Only the new failure brings the warning back. Expect one new announcement across both affected windows.

### Edge Cases

Do not load a replacement for a remembered empty selection. If a pane lacks both page and snapshot, show Page unavailable. If the original archive path is unusable, try the source Today and then another eligible Today in that profile. Keep the entry if neither works. A retired profile requires a destination choice. Opening Library with ⇧⌘L while hidden temporarily docks it. Closing restores the previous state unless ⌘S overrides it.

## Screens

| Screen | User stories | Visible states | Mock |
|---|---|---|---|
| B-WindowStates | 1 | Width limits, inactive, 700 pt | [mock](mock/index.html#Default) |
| B-Floating / B-FloatingDark | 1 | Hidden, held, menu, dark | [mock](mock/index.html#Floating) |
| B-FloatingDark | 1 | dark | [mock](mock/index.html#Night) |
| B-FloatingMotion | 1 | Dwell, spring, exit, reduced motion | [mock](mock/index.html#Hidden) |
| B-FloatingMotion | 1 | reduced motion | [mock](mock/index.html#Reduced) |
| B-Fullscreen | 1 | Browser, edge, video | [mock](mock/index.html#Browser) |
| B-Fullscreen | 1 | video | [mock](mock/index.html#Video) |
| B-NoTab | 1 | Hints, unbound, floating | [mock](mock/index.html#Empty) |
| B-NoTab | 1 | unbound | [mock](mock/index.html#Unbound) |
| B-SpacePaging | 2 | Swipe, reversal, Archive, pull | [mock](mock/index.html#First) |
| B-CreateSpace / B-CreateSpaceStates | 2 | Empty, named, busy, failed, retry, dark | [mock](mock/index.html#Start) |
| B-CreateSpaceStates | 2 | dark | [mock](mock/index.html#NightStart) |
| B-Drag | 2 | Line, folder, tile, refusal, dark | [mock](mock/index.html#Press) |
| B-Drag | 2 | dark | [mock](mock/index.html#DarkPress) |
| B-DragPage | 2 | Folder insertion in the original, page target in ledger | [mock](mock/index.html#DragPage) |
| B-DragPage | 2 | Folder insertion in the original | [mock](mock/index.html#Inside) |
| B-Split / B-SplitStates | 2 | Focus, resize, vertical, transfer, unavailable | [mock](mock/index.html#Pair) |
| B-SplitStates | 2 | transfer | [mock](mock/index.html#Remote) |
| B-SplitStates | 2 | unavailable | [mock](mock/index.html#Missing) |
| B-Menus | 2 | Row, move, folder, dock, disabled, dark | [mock](mock/index.html#Rows) |
| B-Menus | 2 | disabled | [mock](mock/index.html#SingleSpace) |
| B-Menus | 2 | dark | [mock](mock/index.html#DarkRows) |
| B-Tooltips | 2 | Hover, held keys, rename, dark | [mock](mock/index.html#Tips) |
| B-Tooltips | 2 | dark | [mock](mock/index.html#DarkTips) |
| B-Library / B-LibraryStates | 3 | Filter, empty, restore, confirm, narrow, floating, dark | [mock](mock/index.html#Browse) |
| B-LibraryStates | 3 | narrow | [mock](mock/index.html#SmallLibrary) |
| B-LibraryStates | 3 | floating | [mock](mock/index.html#FloatArchive) |
| B-LibraryStates | 3 | dark | [mock](mock/index.html#DarkBrowse) |
| B-History / B-HistoryStates | 3 | Search, empty, dismiss, retry, profiles, dark | [mock](mock/index.html#History) |
| B-HistoryStates | 3 | empty | [mock](mock/index.html#EmptyHistory) |
| B-HistoryStates | 3 | profiles | [mock](mock/index.html#ProfileWindows) |
| B-HistoryStates | 3 | dark | [mock](mock/index.html#DarkFailure) |
| B-LibraryStates | 3 | Retired profile, choose destination | [mock](mock/index.html#Retired) |

## Owner decisions on 2026-12-14 (design recommendations)

All three decisions retain current behavior.

| ID | Screen | Difference from U20 | Decision | Requirement |
|---|---|---|---|---|
| SQ-1 | [Enter fullscreen › Browser fullscreen · engine hint](mock/index.html#Full)<br>[Enter fullscreen › Browser edge reveal](mock/index.html#FullEdge) | B-Fullscreen shows the hint only for pages. | Show the engine’s hold-Esc hint on entry to both browser and page fullscreen. Do not repeat it on edge reveal. | FR-002 |
| SQ-2 | [Reveal the sidebar › Look tint · 5 pt inset](mock/index.html#Floating)<br>[Reveal the sidebar › Dark panel](mock/index.html#NightFloat) | B-Floating shows a neutral grey panel. | Match the docked Look when floating. The mock shows a teal Look and dark appearance with no Look set. | FR-002 |
| SQ-3 | [Find an archived tab › Archive · 417 pt](mock/index.html#Archive)<br>[Resize a window › Narrow list · 350 pt](mock/index.html#SmallLibrary) | The board places a 32 pt button at y = 856 in a 900 pt window, leaving 12 pt below it. The app moves that gap above the dock. | Keep 12 pt as a visual dimension under §7. In the B-LibraryStates captures and [mapped values](../../docs/research/mock-values.json), the dock occupies 41 of the 53 pt below the button. | FR-007 |

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** Keep at least 240 pt for the page plus the 10 pt trailing inset when docked. Allow 260 pt total when hidden. Preserve the Look on deactivation.
- **FR-002** In the key window, dwell about 150 ms within 5 pt of the left edge or up to 250 pt outside at window height. Float 5 pt inside three edges with the docked Look. Hide beyond 72 pt to the right of the panel, over 250 pt left of the window or above it. Hold while tracking a menu. Drag below x = 81 pt to collapse. Keep an empty selection visible with bound New Tab and Open Library hints. Show the hold-Esc hint on entry to both browser and page fullscreen. Remove all chrome in page fullscreen.
- **FR-003** Start dragging after 3 pt. Keep the source filled, hide copy actions and draw the line over the copy. Expand a folder after 600 ms. Mark a refused cell at 35% opacity and return the copy in 100 ms on refusal or Escape.
- **FR-004** Share one header across panes. Move the 2 pt ring and selected segment with focus. Leave 10 pt gaps and allow shrinkage. Move pane frames during a drag and resize page content on release. Join an existing split on its axis. Preserve the first window’s layout during transfer.
- **FR-005** Keep the menu anchored to the clicked item. Disable unavailable actions, confirm folder deletion and suppress tips during rename and menu tracking. Show held shortcut keys in the capsule.
- **FR-006** Move the list and favourites by half the horizontal gesture. Keep the header and dock fixed and blend dock selection. Use direction over the last 100 ms or the nearest page at rest. Pull beyond the last space to create. Hide the dock, require a name and disable both buttons during submission. Show Creating… after 250 ms and retain the name on failure.
- **FR-007** Open Archive from Library or past the first space. Keep a 12 pt visual gap between the footer button and the dock. Focus search after settling. Group by closing day. Restore eligible rows in order and close Library on success. Require confirmation before clearing the profile’s archive. Back and Escape exit without changes.
- **FR-008** Show one warning per affected window. Announce it once per profile when it appears. Group further failures while it remains visible. After dismissal, keep retrying silently. A new failed request brings the warning back and triggers one new announcement for that profile. Clear all affected banners on success without a success toast.

### Key Entities

A window remembers a selection per space. Each space belongs to a profile and has its own favourites. One split row represents ordered panes. An archive entry may contain several tabs. History deletion requests and archive entries belong to a profile.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** Both fullscreen exits restore the original sidebar state. Neither edge reveal nor dismissal moves the page by even 1 pt.
- **SC-002** A refused drop moves zero rows. Each focused split has exactly one selected segment. A successful creation adds one space even after a failed attempt.
- **SC-003** Restoring one entry removes exactly that entry. A failed deletion warns two of the three test windows and a successful retry leaves zero warnings.

## Assumptions

[Architecture §7](../../docs/architecture.md#7-macos-ui) and the [review ledger](../../docs/mock-parity.md#review-ledger) cover regular windows. Use 240 pt for comparisons, 173 pt on first open. Example names, content, Looks and failure sequences are fixtures. Downloads details, private windows, system sharing and shortcut editing belong elsewhere. Play advances gestures and timed samples by click.

### Settled differences

Section 7, lines 199, 210, 231 and 237–239, updates the U20 examples. Library uses 112 + 1 + 304 = 417 pt, including Downloads. Below 667 pt only the list shrinks. Preserve the saved width. Confirm deletion of a multi-tab entry. Delete a single tab immediately. Failure keeps the list and explains why.

Keep the inactive Look and a single warning through retry. Omit U20’s success banner. Pane focus has no default shortcut. ⌥⌘←/→ switch spaces. Use a single axis and allow narrow panes as accepted on 20 November. Show Share, Add Split View and Archive Tabs Below on Today, Edit Pinned Page on pins and the current profile on the creation form. See B-Menus, B-HistoryStates and B-SplitStates in the ledger.

Under A’s SQ-3, reserve two columns below 173 pt, three from 173 pt and four from 228 pt, even with empty slots. Four favourites at [173 pt](mock/index.html#Default) fill the first row and the first slot of the second row. A’s SQ-5 keeps the fill at 8%. With Reduce Motion skip panel travel. Hold the panel during mouse-down. The plus indicator belongs only at the last end. Its ring grows from 75 to 162 followed points, reverses colours at 165 and exits in 70 ms.
