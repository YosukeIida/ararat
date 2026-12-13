# Feature Specification: Page and site actions

**Feature Branch**: `docs/page-site-flow`

**Created**: 2026-12-13

**Status**: Screen decisions approved on 2026-12-14. SQ-6 and SQ-7 were unimplemented at the baseline `89872b77`.

**Input**: Compare the seven U20 C boards and the review ledger with the current browser.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Identify the page and use an extension (Priority: P1)

I want to check where I am before copying an address or invoking an extension. Test a fresh window with three pinned actions and no other offers.

1. Select a tab with a long host. Narrow the sidebar from 240 to 199 pt. The suffix stays visible. All three actions move below the field. Unpin one. Two tiles remain. Widen the sidebar and both return to the field.
2. Copy the link. The address stays visible beside a tick and the page shows Link copied for two seconds. Click the address to edit the full URL in the command bar.
3. Open an extension popup and dismiss it. Cancel removal from the action menu. Its pin and tab remain. In Peek, invoking an action explains how to open a tab first.
4. Install Fern from the Web Store without a keyboard shortcut. Check that the dialog in the source window directs you to Site controls. Dismiss it, open Site controls and run Fern without pinning it. Pin and unpin it from the grid. Unpinning removes Fern from the field or overflow row and keeps it in the grid. In a private window check that only extensions allowed there appear. Repeat installation with a shortcut assigned. The dialog retains the shortcut instructions alone.

### User Story 2 - Answer the requesting page (Priority: P1)

I want to know which page receives permission and what I can capture. Test two tabs and a split with the same site on the right.

1. Leave a confirmation open while the tab requests the camera. Switch away and back. Answer the confirmation. Only then does the permission sheet appear. Esc dismisses it without saving. Activate an inactive pane with a pending request. Only that pane dims. Close a tab with unsaved changes. Cancel keeps the tab. Leave removes it.
2. Block notifications alone and check the Notifications row. Block the camera first, then allow or block notifications. Verify both rows. Block the camera. Follow the red dot to the permission menu. Change the value, then reset it. Check the default and a read-only row separately. Open a certificate and close the sheet to return to the page.
3. Drag a region and release to copy it. Cancel another selection with Esc. Capture a whole page, then try one that is too large. Only successful captures replace the clipboard image.

### User Story 3 - Finish and find a download (Priority: P1)

I want to resume a transfer and clear its record without losing the file. Test a regular profile with an earlier download and a separate private window.

1. Start a transfer and hover over Library for 0.2 s. Pause, resume and wait for completion. The ring stops, resumes and disappears when the transfer completes with the list open. Cancel a second transfer. Resume an interrupted item only when offered.
2. Open the full list. Filter by source, clear the results and remove the filter. Other records remain. Clear All leaves active and paused transfers. Verify that saved files still open in Finder.
3. Clear private entries. The regular history stays unchanged. Library does nothing in an empty private window. With no current downloads, clicking Library in a regular window opens Library directly.
4. Open two regular windows in one profile, another profile and two private windows sharing one off-the-record (OTR) profile. With the list closed, test completion, a resumable interruption, a failure and a block in turn. Each time check that both windows of the affected profile show a mark. Open the list in either window by hover or click, or open Downloads in Library. Both marks clear and stay clear after dismissal. Repeat in private windows. Leave results unseen in the other profiles and check their marks persist. Cancel a transfer and restore history after relaunch. Neither produces a mark.

### Edge Cases

A tab with no address keeps a disabled Copy Link. An empty selection has neither button. A failed navigation retains its host. A browser-wide default alone never lights the dot. A region under 2 pt on either axis cancels silently. Missing files cannot be dragged. An unknown total gives no percentage.

## Screens

| Screen | User stories | Visible states | Mock |
|---|---|---|---|
| Address | 1 | Host · 240 pt | [mock](mock/index.html#Host) |
| Address | 1 | Dark Host | [mock](mock/index.html#DarkHost) |
| Address | 1 | Focus | [mock](mock/index.html#Focus) |
| Address | 1 | Dark Focus | [mock](mock/index.html#DarkFocus) |
| Address | 1 | Copy Hover | [mock](mock/index.html#CopyHover) |
| Address | 1 | Dark Copy Hover | [mock](mock/index.html#DarkCopyHover) |
| Address | 1 | Copy Focus | [mock](mock/index.html#CopyFocus) |
| Address | 1 | Dark Copy Focus | [mock](mock/index.html#DarkCopyFocus) |
| Address | 1 | Site Hover | [mock](mock/index.html#SiteHover) |
| Address | 1 | Dark Site Hover | [mock](mock/index.html#DarkSiteHover) |
| Address | 1 | Site Focus | [mock](mock/index.html#SiteFocus) |
| Address | 1 | Dark Site Focus | [mock](mock/index.html#DarkSiteFocus) |
| Page | 1 | No Tab | [mock](mock/index.html#NoTab) |
| Page | 1 | Pending | [mock](mock/index.html#Pending) |
| Page | 1 | Blank | [mock](mock/index.html#Blank) |
| Page | 1 | New Tab | [mock](mock/index.html#NewTab) |
| Page | 1 | Long | [mock](mock/index.html#Long) |
| Page | 1 | Long host · 164 pt | [mock](mock/index.html#Narrow) |
| Page | 1 | IPv6 | [mock](mock/index.html#IPv6) |
| Page | 1 | Private | [mock](mock/index.html#Private) |
| Page | 1 | Internal | [mock](mock/index.html#Internal) |
| Page | 1 | Long Internal | [mock](mock/index.html#LongInternal) |
| Page | 1 | File | [mock](mock/index.html#File) |
| Page | 1 | Long File | [mock](mock/index.html#LongFile) |
| Page | 1 | Data | [mock](mock/index.html#Data) |
| Page | 1 | Offline | [mock](mock/index.html#Offline) |
| Page | 1 | Private Internal | [mock](mock/index.html#PrivateInternal) |
| Offers | 1 | One pin · 72 pt for host | [mock](mock/index.html#Offers) |
| Offers | 1 | Two pins · overflow | [mock](mock/index.html#TwoOffers) |
| Offers | 1 | Password | [mock](mock/index.html#Password) |
| Offers | 1 | Translation | [mock](mock/index.html#Translation) |
| Offers | 1 | Translate Failure | [mock](mock/index.html#TranslateFailure) |
| Pins | 1 | One | [mock](mock/index.html#One) |
| Pins | 1 | Two pins · drag to 199 pt | [mock](mock/index.html#Two) |
| Pins | 1 | Three pins · drag to 199 pt | [mock](mock/index.html#Three) |
| Pins | 1 | Three tiles · unpin Fern | [mock](mock/index.html#OverflowThree) |
| Pins | 1 | Overflow One | [mock](mock/index.html#OverflowOne) |
| Pins | 1 | Five pins · 173 pt | [mock](mock/index.html#Wrapped) |
| Pins | 1 | Pin Focus | [mock](mock/index.html#PinFocus) |
| Pins | 1 | Disabled | [mock](mock/index.html#Disabled) |
| Pins | 1 | Long Badge | [mock](mock/index.html#LongBadge) |
| Pins | 1 | Peek | [mock](mock/index.html#Peek) |
| Extensions | 1 | Context | [mock](mock/index.html#Context) |
| Extensions | 1 | Tile Context | [mock](mock/index.html#TileContext) |
| Extensions | 1 | Managed | [mock](mock/index.html#Managed) |
| Extensions | 1 | Store | [mock](mock/index.html#Store) |
| Extensions | 1 | Shortcut Notice | [mock](mock/index.html#ShortcutNotice) |
| Extensions | 1 | Grid | [mock](mock/index.html#Grid) |
| Extensions | 1 | Right-click Fern to pin | [mock](mock/index.html#PinGrid) |
| Dialog | 2 | Confirm | [mock](mock/index.html#Confirm) |
| Dialog | 2 | Camera and microphone | [mock](mock/index.html#Together) |
| Dialog | 2 | Location | [mock](mock/index.html#Location) |
| Dialog | 2 | Notifications · two buttons | [mock](mock/index.html#Notifications) |
| Dialog | 2 | Long Origin | [mock](mock/index.html#LongOrigin) |
| Dialog | 2 | Waiting | [mock](mock/index.html#Waiting) |
| Dialog | 2 | Narrow Prompt | [mock](mock/index.html#NarrowPrompt) |
| Dialog | 2 | Auth | [mock](mock/index.html#Auth) |
| Dialog | 2 | Close a tab with unsaved changes | [mock](mock/index.html#Unsaved) |
| Dialog | 2 | MIDI · two buttons | [mock](mock/index.html#Midi) |
| Dialog | 2 | First request | [mock](mock/index.html#AnotherRequest) |
| Permissions | 2 | Managed Page | [mock](mock/index.html#ManagedPage) |
| Permissions | 2 | Refused Page | [mock](mock/index.html#RefusedPage) |
| Permissions | 2 | Picture Start | [mock](mock/index.html#PictureStart) |
| Connection | 2 | HTTP · no warning glyph | [mock](mock/index.html#Http) |
| Connection | 2 | Bad | [mock](mock/index.html#Bad) |
| Capture | 2 | Capture | [mock](mock/index.html#Capture) |
| Capture | 2 | Full Capture | [mock](mock/index.html#FullCapture) |
| Capture | 2 | Large | [mock](mock/index.html#Large) |
| Capture | 2 | Capture Failure | [mock](mock/index.html#CaptureFailure) |
| Capture | 2 | Tool Hover | [mock](mock/index.html#ToolHover) |
| Capture | 2 | Tool Focus | [mock](mock/index.html#ToolFocus) |
| Transfer | 3 | Two transfers · 34 of 100 MB | [mock](mock/index.html#Weighted) |
| Transfer | 3 | Start | [mock](mock/index.html#Start) |
| Transfer | 3 | Ask | [mock](mock/index.html#Ask) |
| Transfer | 3 | Reduce Motion · skip flight | [mock](mock/index.html#Quiet) |
| Transfer | 3 | Start without total | [mock](mock/index.html#Unknown) |
| Transfer | 3 | Interrupted · unseen | [mock](mock/index.html#InterruptedDock) |
| Transfer | 3 | Failed · unseen | [mock](mock/index.html#FailedDock) |
| Transfer | 3 | Complete · unseen | [mock](mock/index.html#Finished) |
| Transfer | 3 | Missing | [mock](mock/index.html#Missing) |
| Transfer | 3 | Blocked · unseen | [mock](mock/index.html#BlockedDock) |
| Transfer | 3 | Private · unseen | [mock](mock/index.html#PrivateDock) |
| Transfer | 3 | Private Run Dock | [mock](mock/index.html#PrivateRunDock) |
| Transfer | 3 | Paused · retained ring | [mock](mock/index.html#PausedDock) |
| History | 3 | History | [mock](mock/index.html#History) |
| History | 3 | Window · 600 pt | [mock](mock/index.html#Small) |
| History | 3 | Only earlier sessions | [mock](mock/index.html#Previous) |

## Screen decisions

On 2026-12-14 the owner accepted the design recommendations. SQ-1 through SQ-5 retain current behavior. Stage 1 shows the approved changes for SQ-6 and SQ-7. Current behavior below refers to `89872b77`.

| ID | Screen | Decision | Requirement |
|---|---|---|---|
| SQ-1 | [Answer a page › Camera · temporary grant available](mock/index.html#Camera)<br>[Answer a page › Camera and microphone](mock/index.html#Together)<br>[Answer a page › Notifications · two buttons](mock/index.html#Notifications)<br>[Answer a page › First request](mock/index.html#AnotherRequest) | Block saves the regular site choice. Show origin and requests, Block and Allow, plus Allow this time only if all support it. Omit the checkbox, selectors, icon, extra explanation and count. | FR-003 |
| SQ-2 | [Answer a page › Blocked · Site controls](mock/index.html#Tooltip)<br>[Change site permissions › Blocked Panel](mock/index.html#BlockedPanel)<br>[Check site decisions › Notifications Blocked Panel](mock/index.html#NotificationsBlockedPanel)<br>[Check site decisions › Both Blocked Panel](mock/index.html#BothBlockedPanel)<br>[Check site decisions › Camera Denied Panel](mock/index.html#CameraDeniedPanel) | Keep Site controls. The red dot signals a refusal. Inspect available rows in the popover. | FR-004 |
| SQ-3 | [Inspect the connection › Internal page · capture tiles](mock/index.html#InternalPanel)<br>[Inspect the connection › File Panel](mock/index.html#FilePanel)<br>[Inspect the connection › Offline Panel](mock/index.html#OfflinePanel)<br>[Inspect the connection › Not Secure · red](mock/index.html#ErrorPanel) | Keep both capture tiles on internal pages, files and failed loads. Verify capture on each in the product VM. Show grey No connection information when data is absent and red Not Secure for a connection error. The ungoogled patch removes Safe Browsing, so Dangerous does not occur. | FR-004, FR-005 |
| SQ-4 | [Use page offers › One pin · 72 pt for host](mock/index.html#Offers)<br>[Use page offers › Two pins · overflow](mock/index.html#TwoOffers) | From left to right, pins, password, translation, Copy Link and site controls. One pin leaves 72 pt. Two would leave 44 pt, so both move down. | FR-002 |
| SQ-5 | [Inspect the connection › HTTP · no warning glyph](mock/index.html#Http)<br>[Inspect the connection › Warning](mock/index.html#Warning) | Keep the host and sliders unchanged. Show the amber warning in the footer. | FR-001 |
| SQ-6 | [Track a transfer › Complete · unseen](mock/index.html#Finished)<br>[Track a transfer › Interrupted · unseen](mock/index.html#InterruptedDock)<br>[Track a transfer › Failed · unseen](mock/index.html#FailedDock)<br>[Track a transfer › Blocked · unseen](mock/index.html#BlockedDock) | At `89872b77` only running and paused transfers had a ring. Mark unseen completions, interruptions (even when resumable), failures and blocks on Library. Opening the list clears the mark across the profile. | FR-006 |
| SQ-7 | [Read the address › Secure · one permission](mock/index.html#Secure)<br>[Use pinned actions › Two overflow tiles · 199 pt](mock/index.html#OverflowTwo)<br>[Manage extensions › Install Notice](mock/index.html#InstallNotice)<br>[Manage extensions › Shortcut Notice](mock/index.html#ShortcutNotice) | At `89872b77` the page exposed only pinned actions and the Web Store management text pointed to Window › Extensions. Restore the grid of all extensions in Site controls and change only the management text (when `show_how_to_manage()` is true) to point there. Keep shortcut guidance when a key is assigned. | FR-002 |

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** Show the focused host without port, retaining IPv6 brackets. Fade the first 16 pt of overflowing hosts. Keep the start of filenames and internal URLs. Show only data: for embedded data. Open Edit URL on click. Keep the two 24 pt buttons 4 pt apart and 4 pt from the right. Copy the live address without moving page focus. For HTTP keep the sliders and show the amber warning in the footer.
- **FR-002** Keep pins per profile and badges per focused tab. Reserve 64 pt for the host when fitting pins. Move all pins together to 32 pt rows on the favourites’ columns when necessary. Offer Unpin, Manage Extension and Remove… subject to policy. Place password and translation offers after pins and before Copy Link. List all extension actions for this profile in Site controls, including unpinned ones. Allow invocation and Pin or Unpin where permitted. After a Web Store install, show “Find it in Site controls.” when `show_how_to_manage()` is true. With an assigned key, retain the existing shortcut guidance instead.
- **FR-003** Show one dialog per tab at the top centre of its pane. Limit permission sheets to 340 pt or the pane width. Dim that pane by 6% in light and 25% in dark appearance. Keep the sidebar usable. Give no permission answer Return priority. Block stores a site decision in the regular camera example. Offer Allow this time only when every request supports it.
- **FR-004** Mark refusals in this tab and site-specific blocks. Show available permissions and their permitted choices. Reset only explicit choices. Retain the current value on rejection. Enable certificate viewing only with a chain. All Site Settings… opens the site in Websites or the list if it has no exception. Keep the Site controls tooltip on refusal.
- **FR-005** Offer region and full-page capture in a 262 pt popover. Restrict selection to the focused pane. Report success, excessive size or other failure in a single toast.
- **FR-006** Weight the ring by bytes in the current profile. Skip the 1.10 s flight under Reduce Motion. A click or dwell opens a 240 pt list with newest entries first in 48 pt rows when a session item or resumable interruption exists. All windows in a profile share the Library mark. An unseen completion shows a teal dot and a full ring when no transfer is in progress. Unseen failures and blocks take precedence and show a red dot. An interruption (state 3) counts as a failure even if resumable. Pausing retains the progress ring. Neither pausing nor cancelling adds a dot. Private windows share the mark within one OTR profile, isolated from regular windows. Opening either download list anywhere clears that profile’s marks. Track seen results only for this session. Never mark restored history.
- **FR-007** Keep available actions visible. Show size, time when known and a progress bar during transfer. On completion show size and host in the popover. Permit dragging an existing completed file. Respect the offered Keep and Discard choices.
- **FR-008** Search the profile history by name or source URL. Keep 56 pt row pitch and separate the filename below 264 pt with actions. Clear only removable records in scope. Private lists replace Open in Library with Clear All.

### Key Entities

A tab owns a live address and pending dialogs. A site decision belongs to an origin and profile. A download record tracks a file independently of the file’s existence.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** All three pins remain reachable at both widths in story 1. Copying preserves the full address in every host example. Fern runs from the grid before and after unpinning.
- **SC-002** In story 2 no two prompts overlap in one tab. No other pane dims. Neither cancellation nor failure changes the clipboard.
- **SC-003** At window widths of 600 and 667 pt, every matching removable row disappears on Clear Shown. Zero other records or saved files disappear. Opening a list clears every mark in that profile and none in other profiles. Restored entries produce zero marks.

## Assumptions

The [decisions in §7](../../docs/architecture.md#7-macos-ui) and [review ledger](../../docs/mock-parity.md#review-ledger) define the scope. At `89872b77` the field menu, extension grid and Library marks were unimplemented. Portrait capture and the translation tile are deferred. No built-in blocker is planned. The examples assume a teal Look, two or four favourite columns at the 228 pt threshold and 8% favourite fill. Clicks stand in for time, hover, typing and drag. Clicking the permission sheet text simulates Esc. System sheets and destinations outside C are illustrative.

### Settled differences and examples

The field measures 224 × 36 pt at a sidebar width of 240 pt. The host stays visible while the tick and toast appear. Button focus examples assume Full Keyboard Access. In Three pins, click the sidebar edge to resize. At 199 pt, right-click the first tile, choose Unpin and click the edge again.

Press Esc to dismiss a permission sheet. HTTP examples include the scheme and port. HTTPS omits the scheme. A queued request waits for the visible dialog to close. Navigation drops a page confirmation at the start and pending permission requests on completion. The unsaved changes alert blocks the whole window. Cancelling HTTP authentication shows a sample 401 response in the same tab.

Permissions for lists the available site permissions. HTTPS includes the automatic picture-in-picture default. Translation appears in the field for eligible pages. On internal pages the Extensions section shows “Extensions cannot run on Ararat pages.” in place of the grid. Developer Mode is absent. The popover closes before the certificate sheet opens.

A restored resumable interruption also opens the download list. With only older completions, Library opens directly. Completed rows retain Show in Finder, Open and Remove. A flagged transfer without Remove survives Clear All. Transfers continue when a regular window closes. The system confirmation on closing the last private window is outside the drawing.
