# Saved context and overlay state

```mermaid
erDiagram
    records {
        TEXT kind PK "NOT NULL"
        TEXT id PK "NOT NULL"
        TEXT body "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class records ararat
```

No tables or columns added or changed. The mock reads no database. The diagram shows the app’s saved context.

[日本語](data-model.ja.md) · [System ERD](../../docs/system-erd.md) · [Contract](contracts/command-overlay.md)

[storage.rs](../../core/ararat-core/src/storage.rs) defines records WITHOUT ROWID and the unique index profile_binding_id on records(body) WHERE kind = 'profile_binding'. The paths below refer to [record kinds](../../core/ararat-core/src/model.rs) and JSON fields in records.body. Chromium supplies live documents and profile history.

| Value | Source and scope |
|---|---|
| Window | window.shown_space, window.selected and window.history identify the space, selection and recent items. space.profile limits moves. |
| Tab | item.title, item.kind, item.membership, item.lifecycle and item.archive describe a regular row. Private windows share temporary rows by profile until the last window closes. |
| Destination | settings.little_window_open_in and settings.little_window_close_after supply defaults. little_window_device.remember_frame controls reuse of little_window.x, y, width and height. Page popups never save their frame. |
| Input | The command bar owns typed text, generation, selected target and preview. Find associates the query, count and pending timer with a page and request ID. |
| Feedback | [ClearUndo](../../macos/Sources/Ararat/ClearUndo.swift) keeps the latest action and generation per window. Its five seconds run independently of the visible toast. |
| History deletion | history_purge stores the profile, item ID and change time as a tuple. Dismissing the warning leaves the request pending. |

## Commit a result

```mermaid
stateDiagram-v2
    [*] --> Editing : open
    Editing --> Queued : Return before ready
    Queued --> Resolving : index ready
    Queued --> [*] : dismiss
    Editing --> Preview : arrow
    Preview --> Editing : edit or target lost
    Preview --> Resolving : Return
    Preview --> [*] : Escape
    Editing --> Resolving : click or Return when ready
    Resolving --> Editing : provider unavailable
    Resolving --> [*] : commit
    Editing --> [*] : Escape
```

## Switch tabs and find matches

```mermaid
stateDiagram-v2
    [*] --> Holding : cycle with alternatives
    Holding --> Visible : 150 ms
    Holding --> [*] : release or cancel
    Visible --> Visible : cycle
    Visible --> [*] : release or cancel
```

```mermaid
stateDiagram-v2
    [*] --> Pending : query
    Pending --> Spinning : still pending at 250 ms
    Pending --> Result : reply
    Spinning --> Result : reply
    Result --> Pending : edit
    Spinning --> Pending : edit
    Pending --> [*] : close
    Spinning --> [*] : close
    Result --> [*] : close
```

## Transfer a page and end a private session

```mermaid
stateDiagram-v2
    [*] --> Blank : new window
    Blank --> Live : navigate
    [*] --> Live : routed link
    Live --> Moving : choose space
    Moving --> Live : refusal
    Moving --> Blank : success and keep window
    Moving --> [*] : success and close
    Live --> [*] : user closes
    Blank --> [*] : user closes
```

```mermaid
stateDiagram-v2
    [*] --> Private : first private window
    Private --> Private : open or close another window
    Private --> Private : decline download cancellation
    Private --> [*] : last window closes
```

## Undo a batch

```mermaid
stateDiagram-v2
    [*] --> Offered : clear or archive below
    Offered --> MenuOnly : toast replaced
    MenuOnly --> Offered : newer batch
    Offered --> Offered : newer batch
    Offered --> [*] : Undo or five seconds
    MenuOnly --> [*] : Edit Undo or five seconds
```
