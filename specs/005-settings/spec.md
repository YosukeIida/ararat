# Feature Specification: Settings

**Feature Branch**: `docs/settings-flow`

**Created**: 2026-12-13

**Status**: Draft

**Input**: Compare U20 E with current Settings and page password prompts.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Find and change a setting (Priority: P1)

**Why this priority** Reach the right profile or space without changing another.

**Independent Test** Open Settings from Harbor, then select General. Use two spaces and two profiles. Search for sidebar width, clear the query and follow Look.

**Acceptance Scenarios**

1. Given General, when the query has no match, keep General. Open a match with Return, highlight it and restore the rail on clear.
2. Switch startup and suggestions, choose Dark and reset width. Verify 173 pt and the selected archive interval in the current space.
3. Change one engine, cancel profile deletion, then follow Look to the active space. Refuse a blank name and prevent deletion of the final space.
4. Test matching and unmatched links after changing a route. Check the first match and default respectively. Try a held key twice and a reserved key once.

### User Story 2 - Control profile data (Priority: P2)

**Why this priority** Inspect what a site or extension can use before granting access.

**Independent Test** Use a fictional sign-in, a second profile and a single site override.

**Acceptance Scenarios**

1. Cancel a clear, then clear only history for the last hour. Keep other categories, the second profile, tabs and Archive. Reset Camera to inherit its default.
2. Switch extension profiles and inspect an install. Decline extra permissions and leave the extension awaiting review.
3. Fail authentication and retry. Add a sign-in, edit both fields and discard just the password on Hide. Cancel Delete and check the name draft. Decline a page update with Not Now.
4. Cancel Clear… on one site and stay signed in. Confirm it and check that the site signs out while data for another domain remains.
5. Start an install once, then retry after failure. Check that the button is disabled during installation.
6. Check that the Passwords list uses the shared key icon and that its heading fades on scroll. From an unchanged filtered detail or an Add page opened from the empty list, press Back once to restore the original list and again to leave Passwords. Edit a sign-in or enter a new one, then press Back. Keep Editing retains the input. Discard returns to the original list. After saving, check that Settings history cannot reopen the editor.

### User Story 3 - Connect Macs and check for updates (Priority: P3)

**Why this priority** Review the first merge and recover from interruptions.

**Independent Test** Use a new group, a paused Mac and a build with an update.

**Acceptance Scenarios**

1. Defer the merge, review the mapping and approve. Authenticate and record the phrase. Check the second device ID before pairing. On relay refusal keep local edits.
2. Retry a failed check. Offer restart when ready. Show no usable update action on a development build.

### Edge Cases

An unavailable engine, a last profile, a refused shortcut and a build without updates must leave unrelated choices usable. A password list can be empty even after a successful unlock.

## Screens

| Screen | User stories | Visible states | Mock |
|---|---|---|---|
| General | 1 | Default browser, startup, suggestions, import, Peek and downloads | [mock](mock/index.html#General) |
| Search | 1 | Results, highlight and no match | [mock](mock/index.html#Search) |
| Appearance | 1 | Theme and space Look | [mock](mock/index.html#Appearance) |
| Tabs | 1 | Reset and archive interval | [mock](mock/index.html#Tabs) |
| Shortcuts | 1 | Record, conflict, refusal and reset | [mock](mock/index.html#Shortcuts) |
| Spaces | 1 | Order, direction, detail and deletion | [mock](mock/index.html#Spaces) |
| Last space | 1 | Disabled deletion | [mock](mock/index.html#Last) |
| Profiles | 1 | Name, engine, new space and deletion | [mock](mock/index.html#Profiles) |
| Search engine refusal | 1 | Change refused | [mock](mock/index.html#EngineError) |
| Profile deletion failure | 1 | Retry pending deletion | [mock](mock/index.html#DeleteFailed) |
| Routing | 1 | Rules and test | [mock](mock/index.html#Air) |
| Little Window | 1 | Global shortcut and destination | [mock](mock/index.html#Little) |
| Privacy | 2 | Retention and scoped clear | [mock](mock/index.html#Privacy) |
| Websites | 2 | Defaults, exceptions and reset | [mock](mock/index.html#Websites) |
| Extensions | 2 | Profile, review and install | [mock](mock/index.html#Extensions) |
| Passwords | 2 | Unlock, search, add and edit | [mock](mock/index.html#Passwords) |
| Password unlock failure | 2 | Unlock again | [mock](mock/index.html#Denied) |
| Passwords without biometrics | 2 | Fill switch absent | [mock](mock/index.html#NoBio) |
| Password list failure | 2 | List unavailable | [mock](mock/index.html#LoadFailed) |
| Save password on a page | 2 | Page prompt and dismissal | [mock](mock/index.html#SavePrompt) |
| Update password in Little Window | 2 | Existing account | [mock](mock/index.html#UpdatePrompt) |
| Automatic password save | 2 | Automatic confirmation | [mock](mock/index.html#AutoSaved) |
| Sync | 3 | Setup, mapping and first merge | [mock](mock/index.html#Sync) |
| Sync unavailable | 3 | No service | [mock](mock/index.html#Unavailable) |
| Paused sync | 3 | Local edits retained | [mock](mock/index.html#Paused) |
| Restored sync writer | 3 | Writer replacement | [mock](mock/index.html#Restored) |
| About | 3 | Check and download | [mock](mock/index.html#About) |
| About a development build | 3 | Updates unavailable | [mock](mock/index.html#Dev) |
| About an up-to-date build | 3 | Already current | [mock](mock/index.html#Current) |
| No compatible update | 3 | Compatible build missing | [mock](mock/index.html#Incompatible) |
| Update without total size | 3 | Total unknown | [mock](mock/index.html#Unknown) |
| Update check failure | 3 | Retry check | [mock](mock/index.html#Failed) |
| Current space | 1 | Settings entry and pager | [mock](mock/index.html#Space) |
| Space deletion blocked | 1 | Required for a pending profile deletion | [mock](mock/index.html#Protected) |
| Loading search engines | 1 | Waiting for choices | [mock](mock/index.html#LoadingEngine) |
| Last profile | 1 | Cannot delete | [mock](mock/index.html#LastProfile) |
| Pending profile deletion | 1 | Cancel pending deletion | [mock](mock/index.html#Blocked) |
| Closing profile pages | 1 | Cancel or wait | [mock](mock/index.html#Closing) |
| No routes | 1 | Use default | [mock](mock/index.html#NoRoutes) |
| Shortcut conflict | 1 | Duplicated keys | [mock](mock/index.html#Conflict) |
| Sites with exceptions | 2 | Exceptions | [mock](mock/index.html#Sites) |
| Site detail | 2 | All Site Settings entry | [mock](mock/index.html#Site) |
| Translation exclusions only | 2 | No permission overrides | [mock](mock/index.html#TranslationOnly) |
| No custom sites | 2 | No custom settings | [mock](mock/index.html#EmptySites) |
| Partial clear failure | 2 | Some data could not be cleared | [mock](mock/index.html#ClearError) |
| No installed extensions | 2 | Install from another profile | [mock](mock/index.html#EmptyExtensions) |
| Extension installation failure | 2 | Retry installation | [mock](mock/index.html#InstallFailed) |
| No saved passwords | 2 | Add first entry | [mock](mock/index.html#Empty) |
| Sign-in rejected | 2 | Correct and submit | [mock](mock/index.html#AddError) |
| Automatic password update | 2 | Automatic confirmation | [mock](mock/index.html#AutoUpdated) |
| Approve sync pairing | 3 | Compare device IDs | [mock](mock/index.html#Approval) |
| Recovery phrase authentication failure | 3 | Phrase remains hidden | [mock](mock/index.html#AuthError) |
| Missing destination | 1 | Replace a deleted space | [mock](mock/index.html#MissingRoute) |
| Initial Spaces page | 1 | No previous page | [mock](mock/index.html#FirstSpaces) |
| Unavailable search engines | 1 | Picker unavailable | [mock](mock/index.html#NoEngine) |
| Fill authentication failure | 2 | Previous value retained | [mock](mock/index.html#FillDenied) |

## Screen decisions

On 2026-12-14 the owner accepted the design recommendations. SQ-2 was already settled. Stage 1 shows the approved behavior. SQ-3, SQ-5, SQ-7 and SQ-8 await product implementation and verification.

| ID | Screen | Decision | Story |
|---|---|---|---|
| SQ-1 | [Find a setting › General](mock/index.html#General) · [Find a setting › Already default](mock/index.html#Default) | Keep “Ararat opens links from other apps” and Make Default. Once Ararat is the default, the subtitle shows that status and the button disappears. | 1 |
| SQ-2 | [Route external links › Air Traffic Control](mock/index.html#Air) | Keep the present tense in `574c2726`. Ararat already routes links from other apps. The subtitle reads “Links other apps hand to Ararat follow these routes.” | 1 |
| SQ-3 | [Manage site permissions › Site exceptions](mock/index.html#Site) · [Manage site permissions › Confirm site data removal](mock/index.html#ConfirmSite) | Keep Clear… and ask before clearing site data. Signing out cannot be undone. The app currently clears immediately. | 2 |
| SQ-4 | [Manage spaces › Harbor](mock/index.html#Space) · [Manage spaces › Confirm deletion](mock/index.html#DeleteSpace) | Keep favorites in the confirmation only. Deletion archives favorites, pinned tabs and Today tabs. | 1 |
| SQ-5 | [Edit a sign-in › Masked sign-in](mock/index.html#Detail) · [Edit a sign-in › Add password](mock/index.html#Add) · [Discard unsaved sign-in changes › Discard changes from Both fields edited](mock/index.html#DiscardEdited) · [Unlock saved sign-ins › Left passwords and locked](mock/index.html#PasswordBack) | Include details and Add in Settings history. Toolbar Back restores the list directly if the editor is unchanged. If it has unsaved edits or input, show Discard changes? Show the same prompt when the user cancels Add after entering text. Discard restores the list. Keep Editing preserves the input. Saving removes the editor from Settings history. Currently, Back leaves Passwords and locks the list. | 2 |
| SQ-6 | [Set up sync › Set up sync](mock/index.html#Sync) · [Set up sync › Deployment details](mock/index.html#Create) · [Manage synced Macs › Devices](mock/index.html#Devices) | Keep relay origin, deployment generation and operator public key visible. Omit the three unbuilt controls for choosing what syncs, changing server and turning sync off. | 3 |
| SQ-7 | [Manage extensions › No extensions](mock/index.html#EmptyExtensions) · [Manage extensions › Installing](mock/index.html#Installing) | Use an Install button under Installed in Other Profiles. The current switch suggests that a one-time installation can be toggled off. | 2 |
| SQ-8 | [Unlock saved sign-ins › Locked passwords](mock/index.html#Passwords) · [Unlock saved sign-ins › Scrolled passwords](mock/index.html#SavedScrolled) | Use the shared 56 pt `key` icon and fade the page heading on scroll. Passwords currently uses a dedicated heading with `key.fill`. The heading stays opaque as the toolbar title appears on scroll. | 2 |

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** Offer all fourteen panes, Back and Forward, grouped search results, arrow selection, Return and a visible target row.

- **FR-002** Show browser status, launch and quit choices, suggestion disclosure, import when available, Peek and download options. Separate theme, space Look, row visibility, tooltips, width and archive timing.

- **FR-003** Keep engines per profile. Confirm deletion and report blocked operations. Show the space’s read-only profile. Support order, direction, link tests, Little Window behavior and shortcut reassignment with refusal feedback.

- **FR-004** Separate privacy defaults from profile clearing. Disable Clear for an empty selection. Distinguish site overrides, translation exclusions, site data and permission reset. Clear… must name the site and warn about sign-out. Cancel preserves its data. Only confirmation clears it.

- **FR-005** Scope extension installation and permission review to the chosen profile. Lock saved sign-ins until authentication succeeds. Require fresh authentication to change verification before filling. Support masked page prompts, filtering, reveal, editing and confirmed deletion. Use a button for installation and disable it while installing. Use the shared key icon and fade the Passwords heading on scroll. From detail or Add, toolbar Back restores the unlocked list and its filter when the editor is unchanged. With unsaved edits or new input, show Discard changes? Show the same prompt when the user cancels Add after entering text. Discard restores the list. Keep Editing preserves the input. After a successful save, return to the list and remove the editor from Settings history.

- **FR-006** Require deployment details and first merge approval. Offer group creation, pairing and phrase recovery with review of conflicts and mappings.

- **FR-007** Identify each device before approval or removal. Distinguish unavailable, paused and restored workspaces.

- **FR-008** Show version, update availability, progress, recovery action, automatic checks and credits.

### Key Entities

A profile owns spaces, sign-ins and site rules. A route maps a URL condition to a destination. A sync group records devices and a reviewed mapping between local and shared data.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** Reach all 14 panes from General. Both test links resolve correctly. Changing one engine changes zero other profiles.

- **SC-002** Expose zero saved rows after refusal. Discard exactly one of two edits. Clear only the selected category and profile.

- **SC-003** Enable no group before approval. Retain all local edits during a pause. Show restart only in the ready state across ten update states.

## Assumptions

Settings, `⌘,` and Space Settings open the displayed space or the space list if missing. Manage Spaces opens the list. Private windows use the regular root. Reopening preserves history. A missing space redirects to Spaces.

All Site Settings stacks the site over Websites. The browser password entry opens Passwords. Leaving or closing locks it and loses drafts without asking. A search hit in Passwords also resets its editor.

General and the command bar lead to Arc import. The Passwords checkbox belongs to import. Selecting the import search result highlights it. Return also starts import.

The screen decisions above take precedence over the baseline at `4368f242`, [§7](../../docs/architecture.md#7-macos-ui) and the [comparison](../../docs/mock-parity.md). Sync exists despite the phase 8 note. Blocking belongs to extensions. Save Changes appears after editing.

Play uses fictional records and fixed examples. Tap fields to enter sample text and the scroll edge to change the visible section. Tap a busy screen, waiting message or update title to advance. Changes in external dialogs are simulated. Rail jumps start independent examples. System dialogs, import, Look editing, network and restarts are outside this drawing.


### Differences from U20

Reset restores 173 pt. The 240 pt example is for comparison. Keep A’s two columns below 228 pt and four above or at that width, with 8% fill for hover, press and selection. Keep B’s 417 pt Library. Only its list shrinks below 667 pt. A and B cover those drawings.

Show Make Default only before acceptance and show the download folder by name. Select engines in Profiles. Omit deferred spelling, page zoom, Protection, Add from Arc and Find more in Extensions.

Choose one of five ranges and any of three types for the named profile. Clear history, cookies and other site data, or cache. Present one confirmation at a time for extension removal, profile deletion, browsing data removal and site data removal. Return and Escape cancel. Resetting site permissions leaves translation, Reset and Clear… on the detail page. HTTPS sites with exceptions also show automatic picture-in-picture with Use default.

Deleting a space archives favorites, pinned tabs and Today tabs. Back to a deleted space opens Spaces. A space needed to finish profile deletion cannot be deleted.

History starts at Spaces. Choose Manage Spaces in Profiles and go Back to Profiles. The space pager stops at each end. Play links Back where the preceding page is known.

Changing Fill passwords requires fresh device authentication. Success changes the switch. Failure retains its value and explains the refusal. The inviting Mac keeps Devices above Pair a Mac. Cancelling on the joining Mac clears the pairing code.
