# Window interaction contract

[日本語](sidebar-state.ja.md) · [Records and states](../data-model.md) · [Play](../mock/index.html#Default)

| Requirement | Action and observable result |
|---|---|
| FR-001 | Resize between 164 and 500 pt. Keep 240 pt for the page and 10 pt trailing. Hidden minimum is 260 pt. Reload appears at 200 pt and Toggle Sidebar at 232 pt. |
| FR-002 | With a selection, ⌘S hides. Dwell 150 ms at x = −250 to 5 pt within the key window’s height. Inset the overlay 5 pt. Hold during menu or mouse tracking. Hide above the window, past the left limit or over 72 pt beyond the panel. Collapse below x = 81 pt. Keep bound hints and the panel for an empty selection. Only browser fullscreen permits reveal. Restore on exit. |
| FR-003 | [SidebarDrag.swift](../../../macos/Sources/AraratUI/SidebarDrag.swift) starts at 3 pt. Keep the line above the copy. Refold on leaving a temporary folder. Escape or rejection returns the copy in 100 ms without a move. Dim another profile to 35%. |
| FR-004 | A page drop joins the existing axis. Focus moves the shared host, segment and 2 pt ring together. Keep 10 pt gaps. Resize frames during drag and content on release. Preserve the layout when another window takes a pane. Without a snapshot or page show Page unavailable. |
| FR-005 | [SidebarView.swift](../../../macos/Sources/AraratUI/SidebarView.swift) anchors menus at the target. Disable invalid moves. Confirm folder deletion. Suppress key hints during tracking and rename. |
| FR-006 | Track at half speed with header and dock fixed. Use direction in the last 100 ms or nearest space at rest. [CreateSpaceView.swift](../../../macos/Sources/AraratUI/CreateSpaceView.swift) hides the dock and rejects blank names. Disable both buttons during submission. Show Creating… after 250 ms. Retain the name after failure. |
| FR-007 | [LibraryView.swift](../../../macos/Sources/AraratUI/LibraryView.swift) keeps a 113 pt rail and shrinks the 304 pt list below 667 pt. Focus search after settling. Match title or URL. Restore in order to the original path, source Today or another eligible Today in the profile. Ask for a destination for retired profiles. Keep the entry if no destination works. Close on success. Confirm multiple tabs or Clear Archive. Delete a single tab immediately. |
| FR-008 | [WorkspaceSession.swift](../../../macos/Sources/AraratKit/WorkspaceSession.swift) retries after 30 s or on Try Again. Announce once per profile when the warning becomes visible. Further failures while it stays visible share that announcement. Dismiss hides current failures for that profile. Retries of dismissed IDs stay silent. A new failed ID shows the warning again and triggers one announcement across the profile’s windows. Success removes the last warning without a toast. |

[main.swift](../../../macos/Sources/Ararat/main.swift) presents confirmations. [WorkspaceAdapter.swift](../../../macos/Sources/AraratUI/WorkspaceAdapter.swift) queues [Rust operations](../../../core/ararat-ffi/src/lib.rs). The diagrams show asynchronous callbacks and synchronous calls. No UI deadline applies. The 250 ms delay changes the label only. The mock shows local clearing. With sync, confirm only the previewed IDs.

```mermaid
sequenceDiagram
    participant UI as Window
    participant Host as AppKit and engine
    UI-)Host: Request fullscreen
    alt Entry succeeds
        Host--)UI: Enter and show hold Esc
        Host--)UI: Exit and restore saved state
    else No entry
        UI->>UI: Keep original frame
    end
```

```mermaid
sequenceDiagram
    participant UI as Sidebar
    participant OS as AppKit
    participant Q as WorkspaceAdapter
    participant Core as WorkspaceStore
    opt Destructive action requiring confirmation
        UI-)OS: Present sheet
        OS--)UI: Cancel leaves state intact or confirm
    end
    opt Confirmed or direct edit
        UI-)Q: Queue create, move, split, restore or delete
        Q->>Core: Apply edit synchronously
        alt Accepted
            Core-->>Q: Snapshot
            Q--)UI: Refresh selection and rows
        else Rejected or write fails
            Core-->>Q: Error
            Q--)UI: Keep input or list and report failure
        end
    end
```

```mermaid
sequenceDiagram
    participant Q as WorkspaceSession
    participant E as Engine
    participant Store as WorkspaceStore
    participant W as Profile windows
    Q-)E: Purge item history at changedAt
    E--)Q: Completion
    opt Engine succeeds
        Q->>Store: Acknowledge request synchronously
        Store-->>Q: Success or error
    end
    alt Both succeed
        Q--)W: Remove resolved ID and update warning
    else Either fails
        Q--)W: Show undismissed failures
        Q-)Q: Retry after 30 s or on Try Again
    end
```
