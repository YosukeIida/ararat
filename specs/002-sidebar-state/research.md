# Why the panel moves and the page stays put

[日本語](research.ja.md) · [Specification](spec.md) · [Review ledger](../../docs/mock-parity.md#review-ledger)

The owner accepted the design recommendations on 14 December 2026. All three questions are closed.

| Decision | Reason and evidence |
|---|---|
| SQ-1 · Show hold-Esc on entry to both fullscreen modes | U20 B-Fullscreen limits the hint to pages. The engine supplies it for both entries. Edge reveal changes only the sidebar, so [FullEdge](mock/index.html#FullEdge) has no new hint. |
| SQ-2 · Keep the space Look | The neutral panel in B-Floating would discard the opening space’s tint. Compare [Floating](mock/index.html#Floating) with [NightFloat](mock/index.html#NightFloat), which uses the default dark panel without a Look. |
| SQ-3 · Leave 12 pt above the dock | U20 leaves 12 pt below a 32 pt button at y = 856 in a 900 pt window. [SidebarState.swift](../../macos/Sources/AraratUI/SidebarState.swift) reserves 32 + 9 pt for the dock. The footer therefore ends 53 pt above the bottom. See [mapped values](../../docs/research/mock-values.json). |

[Architecture §7](../../docs/architecture.md#7-macos-ui) keeps the inactive tint, one axis per split and a warning through retry. U20’s success banner would repeat the result already visible when the warning disappears.

The mock follows [A’s SQ-3 and SQ-5](../001-sidebar/spec.md) with two columns below 173 pt, three from 173 pt, four from 228 pt and 8% fill.

[WorkspaceSession.swift](../../macos/Sources/AraratKit/WorkspaceSession.swift) retries deletion of saved tab history files. Under FR-008, dismissal records the failed request IDs and removes the profile from `announcedProfiles`. A retry of a dismissed ID stays silent. When a new ID fails, [SidebarView.swift](../../macos/Sources/AraratUI/SidebarView.swift) shows the warning again. Only the first window to claim the announcement requests it. Additional failures share the visible warning. See [the dismissal test](../../macos/Tests/AraratUITests/HistoryFailureTests.swift).

The History page is a sample background. Its search results do not establish whether a file was deleted.
