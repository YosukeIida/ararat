# Command bar and overlay contract

[日本語](command-overlay.ja.md) · [Model](../data-model.md) · [Play](../mock/index.html#Home)

| Requirement | Observable result |
|---|---|
| FR-001 | New Tab adds a row only on navigation. Edit URL and Focus Search reuse the page. ⌘Return opens a destination in a new tab. Escape cancels a queued commit. |
| FR-002 | Deduplicate addresses. Keep up to five local rows plus three optional provider suggestions. Click commits the clicked row. On refresh retain the arrow selection by identity or restore the original text and first row. |
| FR-003 | Exclude the current tab or split. Cycle up to five alternatives in both directions. Release before 150 ms to switch directly. Otherwise show previews, favicons or globes. Escape cancels. |
| FR-004 | Inset Find 8 pt from the top and right of the focused page. Disable both arrows for an empty query. Show a blank count, then a spinner if still pending at 250 ms. Zero results show red Not found and disable both arrows. |
| FR-005 | Retry only the affected page. A crash offers Reload. Archive a regular Today tab. Close a private tab or unload a saved pin or favourite. |
| FR-006 | Open one Little Window per link. Disable Open without a URL. ⌘L edits there. ⌘O uses the default. A filtered choice applies once. Archive a user-opened page once on close, excluding blanks and transfers. |
| FR-007 | A popup preserves its opener and viewport below a 48 pt bar. Private popups show a mask and read-only address. Neither popup saves geometry or enters Archive. Private Clear has no Undo. |
| FR-008 | Copy shows Link copied for two seconds. Undo restores unchanged rows unloaded, in order, including split members and prior selection. Edit accepts one Undo within five seconds. ⌘Z stays with the page. |

## Calls across processes and services

[main.swift](../../../macos/Sources/Ararat/main.swift) coordinates windows and [EngineAdapter](../../../macos/Sources/AraratKit/EngineAdapter.swift). Solid arrows with filled heads denote synchronous calls, open heads denote asynchronous events and dashed arrows denote replies. Only the transfer retries below have an explicit deadline here. The timers above govern display or Undo eligibility.

### Search and navigation

```mermaid
sequenceDiagram
    participant Bar
    participant Chromium
    opt enabled regular search
        Bar-)Chromium: Request suggestions for generation
        Chromium--)Bar: Matching generation or no usable rows
    end
    Bar-)Chromium: Resolve search terms
    alt URL available
        Chromium--)Bar: Destination
        Bar-)Chromium: Navigate in target tab
    else unavailable
        Chromium--)Bar: No URL
        Bar->>Bar: Keep editable query
    end
```

### Page results and recovery

```mermaid
sequenceDiagram
    participant Window
    participant Chromium
    Window-)Chromium: Find on focused page
    alt current reply
        Chromium--)Window: Count and active match
    else edited or closed
        Window->>Window: Cancel timer and ignore stale reply
    end
    Window-)Chromium: Retry affected tab
    alt offline or DNS
        Chromium--)Window: Host and error code
    else load or native error
        Chromium--)Window: Show browser content
    end
```

### Transfer and popup ownership

```mermaid
sequenceDiagram
    participant Chromium
    participant Little
    participant Regular
    Chromium-)Little: Page popup with opener
    Little-)Regular: Select space and create provisional row
    alt valid destination and live page
        Regular--)Little: Row ID
        loop retry failed handoff every 100 ms until 10 s deadline
            Little->>Chromium: Move live tab
            Chromium-->>Little: Accepted or refused
        end
        alt accepted
            Little->>Little: Close or leave blank
        else expired or destination changed
            Little-)Regular: Discard provisional row
            Little->>Little: Restore previous item ID
        end
    else no row
        Little->>Little: Retain original page
    end
```

Changing profile requires the associated regular window. Reopening breaks the opener connection. Little Windows never reopen at launch.

### Clipboard and speech

```mermaid
sequenceDiagram
    participant Window
    participant AppKit
    alt URL available
        Window->>AppKit: Write URL to pasteboard
        Window->>AppKit: Post Link copied announcement
    else no URL
        Window->>Window: Skip copy
    end
    opt regular batch
        Window->>AppKit: Post visible message and Undo available
    end
```

The Little Window copy path does not check the pasteboard write result. The announcement request gives no playback confirmation.

### History and updates

```mermaid
sequenceDiagram
    participant Window
    participant Chromium
    participant Sparkle
    Window-)Chromium: Retry deletion for profile
    alt success
        Chromium--)Window: Clear warning across profile
    else failed
        Chromium--)Window: Keep warning until dismissal or resolution
    end
    alt update ready
        Sparkle-)Window: Offer restart in About or updater
    else no ready update
        Window->>Window: Omit restart action
    end
```
