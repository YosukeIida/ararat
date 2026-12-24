# Feature Specification: Command bar and overlays

**Feature Branch**: `docs/command-overlay-flow`

**Created**: 2026-12-13

**Status**: Draft

**Input**: Compare the twelve U20 D boards and the CommandBar overview with the current browser.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Choose a destination (Priority: P1)

I want to find a page or run a command without losing my place. A wrong selection can replace the page I am reading.

**Independent test** Open two Today tabs and a pin. Visit a different page and close it. Enable search suggestions for the provider example.

1. In New Tab type reef. Hover over Reef survey and press Return. Check that a search opens. Repeat and click the row to switch tabs. Select it with ↓ and let history arrive. The address and selection stay on Reef survey.

2. Open a history row. Edit the address with ⌘L and compare Return with ⌘Return. Clear the field and press Return to visit the first recent tab. Submit before results are ready and check for a single navigation. Retry an unavailable search.

3. Type set and choose Settings…. Try a folder and a move separately. Hold Control while cycling forward and back. Cancel once, then release Control to switch. Repeat with a short press.

### User Story 2 - Read and recover a page (Priority: P1)

I need the current match and a way back to the same page after a failure. Retrying the wrong tab would interrupt other work.

**Independent test** Use a page with three occurrences of tide, one of lantern, and none of basalt. Repeat with a slow first search. Prepare offline, DNS, connection, and crash examples.

1. Open Find, enter tide and wait. Check all three positions, both directions, one match, and no matches. Close during a pending search and check that the spinner stays hidden.

2. Retry offline and DNS failures with and without a connection. Expand the certificate details. Reload each crashed page. Repeat with the secondary action and compare Today, a pin, and a private tab.

### User Story 3 - Keep window actions separate (Priority: P1)

I want to move a live page, keep private work separate, and undo a batch in the window where I ran it. Mixing windows could expose a visit or restore the wrong tabs.

**Independent test** Use two spaces, two profiles, a regular window, and a private window. Prepare a presenter page, a deletion failure, and an update ready to install.

1. Copy a link in both windows. Compare the icon, height and announcement. Cancel each Little Window menu and editor. Switch profiles, filter spaces, and move the page. Refuse a move and check the original. Close the opener before opening a nested presenter. Compare a private popup after its opener closes.

2. Compare three unselected private tabs with a fresh window. Search privately. Close the last tab, then repeat with Clear. Check regular history and Archive after reopening.

3. Clear Today while reading a pin. Copy its link and use Edit within five seconds. Repeat with Archive Tabs Below and after expiry. Compare the spoken and visible messages. Retry a failed history deletion and dismiss a second failure. Look for Restart to Update in About.

### Edge Cases

If the active tab cannot be identified, Return in Focus Search leaves it alone. Ignore late results after an edit or dismissal. If a selected result disappears, restore the typed text and first selection. A stale tab action must not affect a replacement tab. With no switch candidates, leave the page alone. Never discard the original page on a refused move. A last private window with active downloads may ask for confirmation first.

## Screens

| Screen | User stories | Visible states | Mock |
|---|---|---|---|
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | Reading | [mock](mock/index.html#Home) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | Reading · dark | [mock](mock/index.html#DarkHome) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | One tab | [mock](mock/index.html#Solo) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | Pointer over Reef | [mock](mock/index.html#Hover) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | Waiting for index | [mock](mock/index.html#Preparing) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | Search only | [mock](mock/index.html#SearchOnly) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | Provider suggestions | [mock](mock/index.html#Suggested) |
| D-CommandBarRows | 1 | Promoted command | [mock](mock/index.html#SettingsQuery) |
| D-CommandBarRows | 1 | Space and folder rows | [mock](mock/index.html#Travel) |
| D-CommandBarRows | 1 | Translate page | [mock](mock/index.html#Translate) |
| D-CommandBarRows | 1 | Save password | [mock](mock/index.html#Offer) |
| D-CommandBarRows | 1 | Reopen closed tab | [mock](mock/index.html#Restore) |
| D-FindBar / D-FindBarPage | 2 | Article | [mock](mock/index.html#Read) |
| D-FindBar / D-FindBarPage | 2 | Previous hovered | [mock](mock/index.html#Previous) |
| D-FindBar / D-FindBarPage | 2 | Close focused | [mock](mock/index.html#Focus) |
| D-ErrorPages | 2 | Offline | [mock](mock/index.html#Offline) |
| D-ErrorPages | 2 | Name not resolved | [mock](mock/index.html#DNS) |
| D-SadTab | 2 | Today crash | [mock](mock/index.html#Crash) |
| D-SadTab | 2 | Pinned crash | [mock](mock/index.html#PinCrash) |
| D-ErrorPages | 2 | Certificate warning | [mock](mock/index.html#Certificate) |
| D-ErrorPages | 2 | Connection refused | [mock](mock/index.html#Refused) |
| D-LittleWindow | 3 | Little Window | [mock](mock/index.html#Little) |
| D-LittleWindow | 3 | Open hovered | [mock](mock/index.html#OpenHover) |
| D-LittleWindow | 3 | Open focused | [mock](mock/index.html#OpenFocus) |
| D-LittleWindow | 3 | Menu button hovered | [mock](mock/index.html#Chevron) |
| D-LittleWindow | 3 | No address | [mock](mock/index.html#Blank) |
| D-LittleWindow | 3 | Destination unavailable | [mock](mock/index.html#Refusal) |
| D-LittleWindow | 3 | Close after opening off | [mock](mock/index.html#Keep) |
| D-LittleWindow / D-PrivateWindow | 3 | Open a presenter | [mock](mock/index.html#Presenter) |
| D-LittleWindow / D-PrivateWindow | 3 | Private presentation | [mock](mock/index.html#PrivatePresenter) |
| D-PrivateWindow | 3 | Fresh private window | [mock](mock/index.html#PrivateStart) |
| D-PrivateWindowEmpty | 3 | Three unselected tabs | [mock](mock/index.html#NoSelection) |
| D-PrivateWindow | 3 | Private crash · previous label | [mock](mock/index.html#CurrentCrash) |
| D-PrivateWindow | 3 | Private crash · approved label | [mock](mock/index.html#PrivateCrash) |
| D-TabSwitcher | 1 | Hold Control | [mock](mock/index.html#Hold) |
| D-TabSwitcher | 1 | Release early | [mock](mock/index.html#Quick) |
| D-Toasts | 3 | Clear Today | [mock](mock/index.html#Before) |
| D-Toasts | 3 | Undo hovered | [mock](mock/index.html#UndoHover) |
| D-Toasts | 3 | Undo focused | [mock](mock/index.html#UndoFocus) |
| D-Toasts | 3 | Archive below | [mock](mock/index.html#Below) |
| D-Toasts | 3 | Tabs archived · previous announcement | [mock](mock/index.html#Batch) |
| D-Toasts | 3 | Tabs archived · approved announcement | [mock](mock/index.html#BatchProposal) |
| D-Toasts | 3 | Copy a link | [mock](mock/index.html#Copy) |
| D-Toasts | 3 | Partial deletion | [mock](mock/index.html#Failure) |
| D-Toasts | 3 | Retry failed | [mock](mock/index.html#FailedAgain) |
| D-Toasts | 3 | Restart to Update | [mock](mock/index.html#Ready) |

## Screen decisions

### Owner decisions on 2026-12-14 (design recommendations)

| ID | Screen | Decision | Requirement |
|---|---|---|---|
| SQ-1 | [Open a page › Only the typed row](mock/index.html#Miss)<br>[Open a page › Cleared address](mock/index.html#ClearedEdit)<br>[Open a page › Waiting for index](mock/index.html#Preparing)<br>[Open a page › Return queued](mock/index.html#Queued) | Keep only Search on a miss. Show recent tabs after clearing Edit URL and open the first on Return. Queue input without a progress line. | FR-001 |
| SQ-2 | [Open a page › Search only](mock/index.html#SearchOnly)<br>[Open a page › Search engine unavailable](mock/index.html#Unavailable)<br>[Run a command › Save password](mock/index.html#Offer)<br>[Run a command › Translate page](mock/index.html#Translate)<br>[Open a page › Provider suggestions](mock/index.html#Suggested) | Keep Search…, Search engine unavailable., and eligible password and translation actions in the second row when a first row exists. §7’s limit covers five local rows. Up to three provider suggestions can follow. | FR-002 |
| SQ-3 | [Browse privately › Private results](mock/index.html#PrivateQuery) | Show “Nothing is added to history in a private window.” without an icon. | FR-007 |
| SQ-4 | [Undo a batch › Link copied](mock/index.html#Copied)<br>[Open in a space › Link copied](mock/index.html#LittleCopy) | Little Window now uses the same 40 pt Link copied toast, 14 pt link icon and VoiceOver announcement request as the regular window. Playback remains unverified. | FR-008 |
| SQ-5 | [Browse privately › Three unselected tabs](mock/index.html#NoSelection)<br>[Browse privately › A private page](mock/index.html#Private) | With no selection, show Private Browsing and one sentence about history and the workspace. Keep Library and +. Omit the deletion footnote because windows can share Today rows. | FR-007 |
| SQ-6 | [Recover a page › Offline](mock/index.html#Offline)<br>[Recover a page › Name not resolved](mock/index.html#DNS)<br>[Recover a page › Connection refused](mock/index.html#Refused) | Use Ararat only for offline and the two name errors. Chromium currently handles refusals, timeouts, and resets. Extending the Ararat page to those failures without changing its error labels would misidentify them as DNS errors. | FR-005 |
| SQ-7 | [Update › Restart to Update](mock/index.html#Ready) | Offer Restart to Update in About and keep the updater dialog. Omit U20’s persistent Restart toast. | FR-008 |
| SQ-8 | [Open a page › Pointer over Reef](mock/index.html#Hover)<br>[Open a page › Search and tabs](mock/index.html#Query) | Keep the accent on the Return target, 8% tint on hover, and the current 2 pt stroke instead of U20’s 1 pt. | FR-002 |
| SQ-9 | [Find on a page › Empty field](mock/index.html#Find)<br>[Find on a page › First match](mock/index.html#Count) | Inset Find 8 pt from the top and right edges of the page. | FR-004 |
| SQ-11 | [Run a command › Space and folder rows](mock/index.html#Travel)<br>[Run a command › Reopen closed tab](mock/index.html#Restore) | Use Reopen Closed Tab for the latest entry and keep Switch to, Go to, and Move Tab to in row titles. Individual restore belongs to Library. | FR-002 |

### Design decision on 2026-12-13

| ID | Screen | Decision | Requirement |
|---|---|---|---|
| SQ-10 | [Browse privately › Private crash · previous label](mock/index.html#CurrentCrash)<br>[Browse privately › Private crash · approved label](mock/index.html#PrivateCrash)<br>[Undo a batch › Tabs archived · previous announcement](mock/index.html#Batch)<br>[Undo a batch › Tabs archived · approved announcement](mock/index.html#BatchProposal) | A crashed private tab closes without entering Archive, so its button reads **Close Tab**. For a batch with Undo, announce the visible message followed by “Undo available.” Clear announces “Tabs cleared. Undo available.” Archive Tabs Below announces “Tabs archived. Undo available.” | FR-005 / FR-008 |

The two screens marked “previous” preserve the comparison before the fix. Unit tests cover the private label and announcement requests. The live private crash window and actual speech remain unverified.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** New Tab creates a Today row only on navigation. Edit URL selects the address. Return navigates in place there and in Focus Search. ⌘Return opens a new tab for a destination. Keep search errors editable. Accept early input and defer Return until ready. Esc returns to the originating window.

- **FR-002** List up to five recent alternatives in this space for empty input. Label Today and Pinned. For text, put Search or Open URL first, then the best command prefix by title or word, tabs, history, and remaining commands. Deduplicate addresses. Never promote space, folder, or move actions. Restrict moves to this profile. Place an eligible password or translation action second when a first row exists. A password offer can also appear with an empty query, first if there are no recent tabs. Keep five local rows at most. Append up to three distinct provider suggestions when enabled and the field can stay put. Only arrows change the field preview. Hover leaves Return alone. A click acts on that row.

- **FR-003** Centre up to five alternatives on the window, excluding the current tab or split. Short presses switch directly. Reveal at 150 ms without fading. Use current bindings, wrap both ways, commit on Control release, and cancel on Esc. Fall back from a 156 × 104 pt preview to a large favicon or globe. Clear previews for committed about:blank and about:srcdoc.

- **FR-004** Inset the 40 pt Find bar 8 pt from the top and right edges of the focused page. Leave its count blank until results arrive. Spin only for a request still pending after 250 ms, including the first. Replace the spinner with a right-aligned count or red Not found. Announce changes through VoiceOver. Disable both arrows for an empty query or zero results. Stop on edit, completion, or close.

- **FR-005** Show the host, error code, and Try Again for offline and both DNS failures. Keep other network and certificate pages in the browser’s standard view. Mark a crashed row with a warning. Offer Reload and archive a regular Today tab or close a loaded pin, favourite, or private tab. Retain saved pins and favourites.

- **FR-006** Give each routed link its own Little Window. Disable Open until there is an address. ⌘L edits in that window. ⌘O uses the highlighted default. A filtered choice applies once. Move the live page into Today and close or reopen a blank window per preference. Reopen in a new profile only with the associated regular window available. Preserve the original until success. Archive user-opened pages on close once, excluding blanks and transfers. Never restore Little Windows at launch.

- **FR-007** Keep a page popup’s profile, connection to its opener, and requested viewport below a draggable 48 pt bar. Changing profile breaks that connection. Private popups have a read-only address and mask. Neither kind saves geometry or enters Archive. Windows of the same private profile share Today rows. Show a dark Today list without regular history, provider suggestions, or saved icon lookups. Closing the last tab closes the window. Clear offers no Undo. Release the workspace after its last window closes.

- **FR-008** Replace the window’s toast on the next action. In regular and Little Windows, show Link copied with a 14 pt link icon in a 40 pt toast for two seconds. Request a VoiceOver announcement of Link copied. Clear and Archive Tabs Below allow one Undo of the latest batch within five seconds, including from Edit after replacement. Leave ⌘Z to the page. Restore unchanged rows unloaded in order, with split members and prior selection. Match announcements to visible messages. Show failed history deletion above the dock across the affected profile until dismissed or resolved. Offer restart in About or the updater dialog.

### Key Entities

A result identifies a destination or action. A window owns the current selection and feedback. A profile scopes history. An undo batch identifies the affected rows and their prior order.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** In all three selection tests (hover then Return, click, arrows then refresh), open only the intended target. Cancel changes zero tabs.

- **SC-002** Report 3, 1, and 0 matches correctly with no stale spinner. Each retry affects only one page. Retain every saved pin after Close Tab.

- **SC-003** Leave zero private rows in regular history or Archive. Create one Today row per successful transfer and none on refusal. Restore both test batches within the deadline and neither after expiry.

## Assumptions

The private example begins with one New Tab. Edit URL shows the field after clearing it. Type the first address there. On exit the regular window remains. The two Focus Search submissions both fail on the first attempt and succeed on retry. The field accepts input before suggestions arrive. With suggestions enabled, provider responses can appear below local results. The Little Window example uses only the typed address. See [§7](../../docs/architecture.md#7-macos-ui) and the [comparison](../../docs/mock-parity.md#review-ledger). SQ-2 and SQ-6 clarify the row limit and error pages in §7. The speech examples describe the requested announcements. Audio was not tested. The three unselected private rows illustrate a state, not the result of closing the last tab. Private windows hide the space switcher and retain Library and + as shown in the comparison. Library can show session downloads there. Keep A’s four slots at 240 pt and 8% fill. Library belongs to B. Settings and browser dialogs show only the relevant step. In Play, tap fields for sample text and hints for keys. Tap the page to advance time. No network requests or real system actions occur.
