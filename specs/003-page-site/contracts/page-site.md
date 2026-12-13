# Page and site interaction contract

[日本語](page-site.ja.md) · [Model](../data-model.md) · [Play](../mock/index.html#Host)

| Requirement | Observable result |
|---|---|
| FR-001 | Fade the first 16 pt of a long host. Preserve IPv6 brackets and filename starts. Show only data: for embedded data. Edit opens the address. Copy preserves focus. |
| FR-002 | Reserve 64 pt for the host. Move every pin to 32 pt rows together. Enforce policy in both menus. SQ-7 keeps unpinned actions reachable from Site controls. |
| FR-003 | One prompt per tab, at most 340 pt wide. Dim only the requesting pane by 6% or 25% in dark mode. Return grants nothing. Escape dismisses. |
| FR-004 | Reset only explicit choices. Keep the old value on rejection. Open Websites at the exception or its list. Enable certificate viewing only with a chain. |
| FR-005 | The 262 pt panel offers region and full page. Confine selection to the focused pane. Cancel silently. Show one toast per result. |
| FR-006 | Skip the 1.10 s flight under Reduce Motion. Click or dwell 0.2 s for a 240 pt list of 48 pt rows, newest first. Include resumable interruptions. Opening either list clears only this profile. |
| FR-007 | Show offered actions and known progress. Drag requires a completed, openable file still on disk. Keep and Discard follow engine choices. |
| FR-008 | Search name or source URL. Keep 56 pt pitch. Below 264 pt separate the filename from actions. Clear only matching removable records in states 1–3. Private lists offer Clear All instead of Library. |

## Calls from the window

[main.swift](../../../macos/Sources/Ararat/main.swift) connects [EngineAdapter.swift](../../../macos/Sources/AraratKit/EngineAdapter.swift) to AppKit. Solid arrows are synchronous requests, open arrows are asynchronous events and dashed arrows are returns. No additional UI timeout applies to these calls. Dwell and flight durations govern presentation only.

### Address and offers

```mermaid
sequenceDiagram
    Window->>Engine: Read focused page and actions
    Engine-->>Window: Live URL and offers or unavailable
    alt Copy with URL
        Window->>Pasteboard: Write address
    else No URL
        Window->>Window: Disable copy
    else Extension or password offer
        Window->>Engine: Request action for this tab
        Engine--)Window: Popup or sheet or unavailable
    else Translate
        Window-)Translation: Request translation
        Translation--)Window: Translated page or failure
    end
```

### Permissions and certificates

[SiteControlsPopover.swift](../../../macos/Sources/AraratUI/SiteControlsPopover.swift) closes before presenting the system sheet.

```mermaid
sequenceDiagram
    Engine-)Window: Request permission for a document
    Window-)Engine: Answer or dismiss
    Window->>Engine: Change site choice
    Engine-->>Window: Refresh or retain on rejection
    alt Certificate chain available
        Window->>SecurityInterface: Present certificate sheet
        SecurityInterface--)Window: Sheet ended
    else Missing chain
        Window->>Window: Disable certificate action
    end
```

### Capture

```mermaid
sequenceDiagram
    Window-)Engine: Document and top-left region or full page
    Engine--)Window: PNG or error
    alt Decodable image
        Window->>Pasteboard: Clear and write PNG
        Window->>Window: Screenshot copied
    else Missing or invalid image
        Window->>Window: Size warning or capture failure
    end
```

### Downloads

[DownloadsModel.swift](../../../macos/Sources/AraratKit/DownloadsModel.swift) rechecks the action before dispatch.

```mermaid
sequenceDiagram
    Engine-)Window: Profile snapshot
    alt Offered command
        Window->>Engine: Action and item id
        Engine-->>Window: Accepted or rejected
        Engine-)Window: Refresh on change
    else Stale command
        Window->>Window: Reject without dispatch
    else Drag
        Window->>FileManager: Check completed file
        FileManager-->>Window: Exists or suppress drag
    end
```
