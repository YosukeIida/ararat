# What the overlays show

[日本語](research.ja.md) · [Plan](plan.md) · [Decisions](spec.md) · [Architecture §7](../../docs/architecture.md#7-macos-ui) · [Capture ledger](../../docs/mock-parity.md#review-ledger)

The owner accepted the design recommendations on 2026-12-14. Design settled SQ-10 on December 13. The comparison uses `c3b9a7e5`.

## Selecting a result

- SQ-1, SQ-2 and SQ-11. [CommandBarController](../../macos/Sources/AraratUI/CommandBarController.swift) retains early input and the last queued Return. A miss leaves Search. Clearing Edit URL restores recent tabs. Focus Search shows “Search…” and reports “Search engine unavailable.” A password or translation offer can take the second slot. The five rows in §7 are local. [The presenter](../../macos/Sources/AraratUI/CommandBarPresenter.swift) allows up to three extra suggestions only when the field stays put. Use Switch to, Go to and Move Tab to so the action is clear. Reopen Closed Tab targets the latest entry. Library selects a particular entry.
- SQ-8. [CommandBarView](../../macos/Sources/AraratUI/CommandBarView.swift) uses a 2 pt stroke where U20 used 1 pt. Keep the 8% hover tint separate from the accent so Return remains predictable. Swift specifies radii of 14 pt and 10 pt with a 10 pt row inset. Keep those measurements. They do not form concentric corners.
- SQ-3 and SQ-5. Use one private history sentence without an icon. Keep Private Browsing when no row is selected, with Library and + in the dock. A deletion footnote would mislead people who share Today across private windows.

## Recovery and feedback

- SQ-6. §7 also names connection failures. [The engine](../../engine/ararat/ararat_tab.mm) forwards only ERR_INTERNET_DISCONNECTED, ERR_NAME_NOT_RESOLVED and ERR_NAME_RESOLUTION_FAILED. Chromium retains refusals, resets, timeouts and certificate pages. This avoids calling a refusal a DNS failure.
- SQ-9. [The container](../../macos/Sources/AraratUI/SidebarContainerView.swift) insets Find 8 pt from the top and right edges to leave room for its shadow and focus border. [FindBarView](../../macos/Sources/AraratUI/FindBarView.swift) delays the spinner by 250 ms. Run 9zzi observed it at 343 and 360 ms. Neither capture confirmed that the request was still pending.
- SQ-4. [LittleWindowController](../../macos/Sources/Ararat/LittleWindowController.swift) selects ToastPresentation.height for Copy Link. The 36 pt default applies to other Little Window messages. Run 9zzo at `178f9d8f` confirmed the 40 pt toast, 14 pt icon and announcement request on macOS 27.2.1 and 26.4.
- SQ-10. [WorkspaceAdapter](../../macos/Sources/AraratUI/WorkspaceAdapter.swift) excludes private rows from Archive. [PrivateCrash](mock/index.html#PrivateCrash) uses Close Tab. [BatchProposal](mock/index.html#BatchProposal) requests “Tabs archived. Undo available.” Clear requests “Tabs cleared. Undo available.” CurrentCrash and Batch show previous behaviour. The ledger cites unit tests, not live private crash or Undo captures. VoiceOver playback remains unverified.
- SQ-7. About and the Sparkle dialog already offer restart. Omit U20’s persistent Restart toast so the page can show the latest action.
