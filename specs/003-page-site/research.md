# Evidence for page actions

[日本語](research.ja.md) · [Plan](plan.md) · [Decisions](spec.md) · [Architecture](../../docs/architecture.md) · [Review ledger](../../docs/mock-parity.md)

The owner approved all seven recommendations on 2026-12-14. This review covers `develop` at `b545ea99`.

| Decision | Reason and alternative considered |
|---|---|
| SQ-1 | [The prompt](../../engine/ararat/ararat_permission_prompt.cc) groups requests. One unsupported request rules out a temporary grant. Block already stores the regular decision. A remember box would duplicate that choice. |
| SQ-2 | The red mark covers refusals in the tab and saved blocks. A count in the tooltip could disagree with the available rows. Keep Site controls and inspect the rows. |
| SQ-3 | [Site controls](../../macos/Sources/AraratUI/SiteControlsPopover.swift) keeps both capture buttons. Missing connection data gets a grey label. Errors get red Not Secure. The approved design omits Dangerous. Capture on internal pages, files and failed loads still needs VM evidence. |
| SQ-4 | Pins precede password and translation offers. One leaves 72 pt. Two leave 44 pt, below the 64 pt reserve. [Overflow](../../macos/Sources/AraratUI/ExtensionActionViews.swift) moves the group together to keep every action reachable. |
| SQ-5 | HTTP keeps the same sliders. The amber footer conveys the warning without taking space from the host. |
| SQ-6 | A progress ring alone disappears at completion. [DownloadResults](../../macos/Sources/AraratKit/DownloadsModel.swift) now retains unseen results across windows in one profile (`0610d3b4`). Run 9zzp (`94d52d92`) confirmed the completion mark, clearing on open and the red dot for a resumable interruption. The dot for an actual block remains unverified. |
| SQ-7 | At `2a3dc69b`, the page showed only [pinned actions](../../macos/Sources/Ararat/main.swift). The grid in `feat/extension-grid` (`5d0e5fa8`) includes unpinned actions. The notice points to Site controls when it shows management guidance. An assigned shortcut takes precedence. VM checks on macOS 26.4 and 27 confirmed unpinned access, popup display, pinning and the notice text without an assigned shortcut. The shortcut case was not exercised. |

At `2a3dc69b`, [SidebarDrag.swift](../../macos/Sources/AraratUI/SidebarDrag.swift) used width and count. At `5d0e5fa8`, the app follows sidebar SQ-3 like the mock. It uses two columns below 228 pt and four at or above it. Grid icons and system colours are examples.
