# Sidebar interaction contract

[Screen links](../spec.md) cover FR-001–008. In SidebarHeaderView.swift, More keeps Reload below 200 pt and Toggle Sidebar below 232 pt. With less than 64 pt for the host, extensions move together. A split changes only the focused target.

SidebarView.swift applies edits through onItemEdit in process. A missing snapshot leaves the view intact. Release toggles folders unless dragging. Clear preserves saved items. Undo skips changed entries. Disable deletion of the last space and site clearing without an HTTP(S) page.

The following diagrams describe the app, using [EngineAdapter.swift](../../../macos/Sources/AraratKit/EngineAdapter.swift). The mock makes no external calls. The sidebar sets no timeout for either operation.

```mermaid
sequenceDiagram
    participant UI as Sidebar
    participant Host as Tab host
    participant Page as Chromium page
    UI->>Host: Dispatch navigation on focused tab (sync)
    Host-)Page: Load or reload (async)
    alt Load completes
        Page--)UI: Update host and clear spinner via host
    else Stop or failure
        Page--)UI: End loading via host
    else Renderer exits
        Host--)UI: Show warning and allow reload
    end
```

```mermaid
sequenceDiagram
    participant UI as Media card
    participant Host as EngineAdapter
    participant Player as Chromium media session
    UI->>Host: performMediaAction (sync, live ID and generation)
    alt Closed, unavailable or rejected
        Host-->>UI: false
    else Accepted
        Host-)Player: Request playback change (async)
        Host-->>UI: true
        Player--)UI: Refresh on session change via host
    end
```
