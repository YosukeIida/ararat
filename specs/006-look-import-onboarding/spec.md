# Feature Specification: Space Looks and Arc import

**Feature Branch**: `docs/look-import-onboarding-flow`

**Created**: 2026-12-13

**Status**: Draft

**Input**: Compare the seven U20 F boards with the current Look editor and optional onboarding window.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Recognise a space by its Look (Priority: P1)

**Why this priority** I want to recognise my space without changing how pages look.

**Independent Test** Start with Harbor and Ridge. Use the space name, dock and Settings in turn.

**Acceptance Scenarios**

1. Open Edit Look… from Harbor. Add two colours, change preset pages and apply Rose. The count stays at three. Remove the selected point. Drag another, close mid-drag and reopen. Only the last completed change remains.
2. Open Appearance › Look and check the highlighted space. Change its colour and check the swatch after dismissal. Compare the same palette with Auto, Light and Dark, including a floating sidebar.
3. Move Transparency through 100% into Glass and back. Compare Grain at 0%, 5%, 50% and 100%. Cancel Use for All Spaces, reopen it and press Escape. Check both Looks after each cancellation. Confirm on retry, then reset Harbor. Ridge retains its copy. On failure check the error and the last saved Look.

### User Story 2 - Choose what to bring from Arc (Priority: P1)

**Why this priority** I need to know whether a second import will add my spaces again.

**Independent Test** Use a fictional source with two profiles and repeat after importing one workspace.

**Acceptance Scenarios**

1. Choose Import… in General and Import from Arc… in the regular command bar separately. Both open category selection directly. Close to General or the browser, respectively. If Arc disappears, check the error at selection.
2. Compare the first selection with a repeat. Clear all categories, then select History alone. Check disabled and enabled Import, the profile names and pin counts. Skip any profile without a destination.
3. With Arc installed and its sidebar missing, check the instruction to open Arc once. Copy Details, repair and retry or leave. With unreadable shortcuts, finish without interruption and find the file only in the final report. Repeat with a missing optional file and check that it produces no warning.

### User Story 3 - Verify the result (Priority: P2)

**Why this priority** I need to tell what arrived before deciding to retry.

**Independent Test** Request the default browser once, then repeat with Not Now. Use simulated system replies.

**Acceptance Scenarios**

1. Follow workspace and browser data progress. Deny access to Arc Safe Storage. Check both profiles, including the skipped password step. Accept on a separate run and inspect duplicates and conflicts.
2. Compare the report against the source with existing spaces in Ararat. Scroll to the last line and continue. Check the system request after completion and the absence of a request after Not Now.
3. Retry a stopped import. Compare the exit action when nothing arrived with a storage failure where some data may have arrived.
4. Close during import. Reopen during work for progress and after hidden completion for the same report, including skips and denials. Check the default request occurs only once. Choose Continue and reopen to confirm that category selection starts a new import.

### Edge Cases

An imported gradient can have unequal radii. Turning preserves them until a drag or radial step. Closing progress can hide the window while work continues. Opening import during that work returns to it. Skip missing optional files silently. When importing Workspace, report unreadable optional files only in the final report. A malformed profile-name list can leave directory names in the preview.

## Screens

| Screen | User stories | Visible states | Mock |
|---|---|---|---|
| Open a Look | 1 | Space name and dock menus | [mock](mock/index.html#Sidebar) |
| Find a space | 1 | Theme and active space | [mock](mock/index.html#Appearance) |
| Choose colours | 1 | Dark control colours | [mock](mock/index.html#Night) |
| Choose colours | 1 | Independent radii | [mock](mock/index.html#Imported) |
| Open a Look | 1 | Failed save | [mock](mock/index.html#Failure) |
| Share a Look | 1 | Failure after one write | [mock](mock/index.html#Mixed) |
| Compare sidebars | 1 | Floating panel | [mock](mock/index.html#Floating) |
| Compare sidebars | 1 | Glass fallback | [mock](mock/index.html#Reduced) |
| Compare sidebars | 1 | Auto · Sky | [mock](mock/index.html#AutoSky) |
| Compare sidebars | 1 | Auto · Orange | [mock](mock/index.html#AutoOrange) |
| Compare sidebars | 1 | Auto · Violet | [mock](mock/index.html#AutoViolet) |
| Compare sidebars | 1 | Auto · Green | [mock](mock/index.html#AutoGreen) |
| Compare sidebars | 1 | Auto · Rose | [mock](mock/index.html#AutoRose) |
| Compare sidebars | 1 | Auto · Slate | [mock](mock/index.html#AutoSlate) |
| Compare sidebars | 1 | Dark · Sky | [mock](mock/index.html#DarkSky) |
| Compare sidebars | 1 | Dark · Orange | [mock](mock/index.html#DarkOrange) |
| Compare sidebars | 1 | Dark · Violet | [mock](mock/index.html#DarkViolet) |
| Compare sidebars | 1 | Dark · Green | [mock](mock/index.html#DarkGreen) |
| Compare sidebars | 1 | Dark · Rose | [mock](mock/index.html#DarkRose) |
| Compare sidebars | 1 | Dark · Slate | [mock](mock/index.html#DarkSlate) |
| Start an import | 2 | Import button | [mock](mock/index.html#General) |
| Start an import | 2 | Import command | [mock](mock/index.html#Command) |
| Start an import | 2 | Command bar closed | [mock](mock/index.html#Browser) |
| Start an import | 2 | Arc unavailable in General | [mock](mock/index.html#NoGeneral) |
| Start an import | 2 | Command unavailable | [mock](mock/index.html#NoCommand) |
| Enter from General | 2 | General · Arc removed after entry | [mock](mock/index.html#GGone) |
| Enter from General | 2 | Discover an earlier import | [mock](mock/index.html#GRepeatReading) |
| Import via General | 3 | Known destination unavailable | [mock](mock/index.html#GUnavailable) |
| Select data in General | 2 | General · Earlier workspace | [mock](mock/index.html#GRepeat3) |
| Enter from General | 2 | General · Required file unreadable | [mock](mock/index.html#GBadChoices) |
| Recover via General | 2 | General · Workspace only · unreadable shortcuts | [mock](mock/index.html#GWarnCheck) |
| Recover via General | 3 | General · Workspace stopped · Not Now | [mock](mock/index.html#GStopped) |
| Recover via General | 3 | General · Write uncertain · Not Now | [mock](mock/index.html#GStore) |
| Close during import via General | 3 | Stopped while hidden | [mock](mock/index.html#GWorkStopped) |
| Close during import via General | 3 | Write uncertain while hidden | [mock](mock/index.html#GWorkStore) |
| Enter from Commands | 2 | Command bar · Arc removed after entry | [mock](mock/index.html#CGone) |
| Enter from Commands | 2 | Discover an earlier import | [mock](mock/index.html#CRepeatReading) |
| Import via Commands | 3 | Known destination unavailable | [mock](mock/index.html#CUnavailable) |
| Select data in Commands | 2 | Command bar · Earlier workspace | [mock](mock/index.html#CRepeat3) |
| Enter from Commands | 2 | Command bar · Required file unreadable | [mock](mock/index.html#CBadChoices) |
| Recover via Commands | 2 | Command bar · Workspace only · unreadable shortcuts | [mock](mock/index.html#CWarnCheck) |
| Recover via Commands | 3 | Command bar · Workspace stopped · Not Now | [mock](mock/index.html#CStopped) |
| Recover via Commands | 3 | Command bar · Write uncertain · Not Now | [mock](mock/index.html#CStore) |
| Close during import via Commands | 3 | Stopped while hidden | [mock](mock/index.html#CWorkStopped) |
| Close during import via Commands | 3 | Write uncertain while hidden | [mock](mock/index.html#CWorkStore) |

## Owner decisions on 2026-12-14 (design recommendations)

[Plan](plan.md) · [Decision evidence](research.md). The product implements SQ-1 through SQ-4. VM run 9zzzb verified them at `94854797`. SQ-5 is approved in the mock and implemented on `fix/look-apply-confirm` (`dcf2c6d0`). VM verification is pending.

| ID | Screen | Decision | Implementation | Requirement |
|---|---|---|---|---|
| SQ-1 | [Start an import › Import available](mock/index.html#General)<br>[Start an import › Import command](mock/index.html#Command)<br>[Enter from General › Workspace + History + Passwords](mock/index.html#GPick7)<br>[Enter from Commands › Workspace + History + Passwords](mock/index.html#CPick7) | Both actions skip Welcome and Source. Show missing Arc at selection. | Both entries now skip Welcome and Source. A retry after Arc returns opens selection. | FR-004 |
| SQ-2 | [Import via General › Importing workspace · Set as Default · Workspace + History + Passwords](mock/index.html#GSetWork7)<br>[Close during import via General › Hidden · Importing workspace · Set as Default · Workspace + History + Passwords](mock/index.html#GHiddenSetWork7)<br>[Close during import via General › Keychain while hidden · Set as Default · Workspace + History + Passwords](mock/index.html#GSetHiddenKey7)<br>[Close during import via General › System request without import window · Workspace + History + Passwords](mock/index.html#GBackgroundAskDone7)<br>[Close during import via General › Finished while hidden · Workspace + History + Passwords](mock/index.html#GFinishedDone7)<br>[Close during import via Commands › Resume · Importing workspace · Not Now · Workspace](mock/index.html#CResumeWork4)<br>[Close during import via Commands › Finished while hidden · Workspace](mock/index.html#CFinishedDone4) | Continue while hidden. Preserve the result for reopening and keep the requested default prompt. | Reopening after completion now restores the result. Continue clears it. The default request runs once. | FR-006 |
| SQ-3 | [Recover via General › Optional file check](mock/index.html#GWarnCheck)<br>[Recover via General › Report · skipped file](mock/index.html#GSibling)<br>[Import via General › Report · Workspace](mock/index.html#GDone4) | Follow U20. List unreadable optional files only in the final report. Skip missing optional files silently. | The report now lists unreadable optional files only for Workspace. Missing files remain silent. | FR-005 |
| SQ-4 | [Recover via General › Required file unavailable](mock/index.html#GUnreadable)<br>[Recover via General › Arc not found](mock/index.html#GAbsent) | Keep the read error. For a missing sidebar, suggest opening Arc once and retrying. | The missing sidebar message now includes “Open Arc once, then try importing again.” It does not check launch history. | FR-005 |
| SQ-5 | [Share a Look › Apply or reset](mock/index.html#Options)<br>[Share a Look › Confirm overwrite · RowLook](mock/index.html#OptionsConfirm)<br>[Share a Look › Applied to both spaces](mock/index.html#Applied)<br>[Share a Look › Partial failure](mock/index.html#Mixed) | Confirm before overwriting every Look because there is no undo. | The editor warns before saving. Cancel and Escape write nothing. Confirm saves in order and keeps earlier successes if a later save fails. | FR-003 |

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** Open the space menu from the name or dock. Edit Look… targets that space. Appearance › Look opens the active space in Spaces and highlights its swatch. Dismiss a menu to its editor or opener. Dismiss the editor to the same sidebar or space page. A space appearance overrides the sidebar only. Auto chooses text contrast over the tint. The surrounding theme controls pages and settings.
- **FR-002** Offer one to three colours. Add at +120° and remove the selected point, selecting its predecessor when possible. Keep the count across two pages of nine presets. For two or three colours, the selected point anchors opposing offsets of 180° or −150°/+150° and neighbouring offsets of 40° or −40°/+40°. Rotate all points together. Left and Right turn 5°, Up and Down change the radius by 6 pt. Offer equivalent spoken controls with point number, hue and lightness.
- **FR-003** Start an unstyled space with one point, 55% Transparency and 5% Grain. Preview each change. Save on release and discard an unfinished gesture on dismissal. Flatten the wave at 100%, light the socket and snap into untinted Glass on further movement with one alignment tick. Return to 100% when leaving. Use 1% keyboard steps and one more for Glass. Show the value tag during dragging. Turn Grain clockwise from the top in 5% steps through 100%. Keep grain with reduced transparency. Reset removes the space Look. Before applying to all, warn that each Look will be overwritten without undo. Give Cancel initial keyboard and accessibility focus. Hide and disable the editor controls while the warning is open. Restore them to the accessibility tree when it closes. Cancel and Escape write nothing. Confirm saves in order and keeps earlier successes. Restore the affected space on a failed save.
- **FR-004** Never require onboarding at launch. When Arc is available, open one shared window from General or the regular command bar. Match title or word prefixes. Skip Welcome and Source. Open choices directly with names, profiles and pinned counts. Report absent Arc here. Disable selection while checking. Initially check Workspace, History and Passwords. Leave Workspace off and explain duplication if an imported space and profile still match. Require at least one selection.
- **FR-005** Keep Arc unchanged. Check the sidebar even for history alone. For an absent app or unreadable sidebar, offer Copy Details, Start Without Import and Try Again. Retry checks the source again. If Arc is installed but the sidebar is missing, suggest opening Arc once and importing again. Never infer launch history. Continue with available data. Skip missing optional files silently. When importing Workspace, report unreadable optional files only in the final report. Close and reopen before starting work to change categories.
- **FR-006** Record Set as Default or Not Now. Show the active operation with a spinner. Run the workspace first if selected, then selected browser data for eligible profiles. Ask macOS once after successful or partial completion only if requested. A refusal leaves the current default. Close hides running work. While work continues, either entry restores progress. Closing must neither cancel the import nor terminate Ararat. After hidden completion, either entry restores the report or failure without repeating the import or system request. Choosing Continue or closing the visible report clears it. Opening import again starts at category selection. While hidden, a password import may prompt for Keychain access before any requested default confirmation. Both prompts are simulations.
- **FR-007** Explain possible Keychain access on the choices page. If needed, macOS asks for Arc Safe Storage during password import. On denial, skip subsequent passwords without another request. Continue history and distinguish denied, skipped, unreadable, unsupported and unavailable outcomes. Exclude sign-in state, archive and extensions.
- **FR-008** Count only imported spaces, pinned tabs, folders, favourites, Looks and routes. Omit this summary without Workspace. Wrap and scroll nonzero exceptions and per-profile results. Distinguish added, existing and expired history and added, existing, conflicting and skipped passwords. Distinguish a missing destination from a registered profile that has become unavailable. Continue closes to General or the browser with the command bar dismissed. A stopped write offers Copy Details and Try Again with the checked data. Offer Start Without Import if nothing arrived and Close if changes are possible.

### Key Entities

A space has an optional Look and belongs to a profile. A visit holds selected categories and a default-browser choice. The result describes this visit, with workspace exceptions and profile outcomes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** A reviewer can identify the edited space from all three openers and distinguish a released change from a discarded drag in each comparison.
- **SC-002** Of eight category combinations, seven enable Import. The reviewer can predict which profiles will be skipped and identify the file behind each warning.
- **SC-003** Both entry routes show the same six counts on the same input. A reviewer can distinguish denial from a skipped profile and recover progress before completion. Each requested completed run produces one default request and Not Now produces zero. Reopening after hidden completion shows the same counts and exceptions.

## Assumptions

[Architecture §7](../../docs/architecture.md#7-macos-ui) and the [parity ledger](../../docs/mock-parity.md#review-ledger) describe the baseline. Use fictional profiles, sample gestures and simulated system replies. Tap a moving point to release it and a progress surface to advance. Closing returns to the initiating surface. A command has already dismissed the bar. Settings and browser chrome outside F are illustrative.

The U20 reset hint shows zero points. The current editor starts at one. The 380 pt editor contains a 340 × 300 pt field with a 150 pt disc radius and 134 pt handle travel. U20 F-Onboarding uses 14 pt horizontal button padding per side. Swift uses 16 pt. Show three favourites in four slots at 240 pt with 8% label fill. Library keeps its separate 417 pt geometry outside this flow.

Before SQ-1, Welcome omitted “on Chromium” and Source described categories instead of local file handling. The former source row had no radio or space count. Selection belongs to F-Onboarding. The three captures are onboarding-what-to-import, onboarding-progress and onboarding-done. The onboarding-error capture shows a failed check, distinct from The import stopped. U20 board 7 offers Back on “No Arc data found”. Board 8 shows a stopped import and leaves optional errors to the report. SQ-3 removed the warning before import. The final screens retain five unfilled dots. The system prompt replaces 3a. Progress omits Cancel and row counts. There is no Choose Folder or Save Report action.

The first example has no matching profile. Without Workspace both Studio and Home are skipped and no Keychain request appears. The repeat example already holds Studio and skips Home. Selecting Workspace includes both. Look save errors illustrate the messages supplied by the store.
