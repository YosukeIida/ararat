# Page context and transfer results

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

No tables or columns added or changed. Only saved context is read from records.

[日本語](data-model.ja.md) · [System ERD](../../docs/system-erd.md) · [Contract](contracts/page-site.md)

[storage.rs](../../core/ararat-core/src/storage.rs) defines records WITHOUT ROWID and the unique index profile_binding_id on records(body) WHERE kind = 'profile_binding'. Chromium maintains its own profile data.

| Value | Source and scope |
|---|---|
| Window | [model.rs](../../core/ararat-core/src/model.rs), records.body by kind. window.shown_space and window.selected identify the saved space and item. space.profile and item.profile_id give profile context. |
| URL | [URLFieldContent.swift](../../macos/Sources/AraratUI/URLFieldContent.swift) supplies the display value. Copy uses the focused live URL. |
| Document | [EngineAdapter.swift](../../macos/Sources/AraratKit/EngineAdapter.swift) supplies the document, origin, available choices, chain and extension actions. Pins follow the profile. Badges follow the focused tab. |
| Transfer | [DownloadsModel.swift](../../macos/Sources/AraratKit/DownloadsModel.swift) reads id, profile, name, url, path, start, received, total, state, paused, running, restored, status and actions. DownloadResults holds outcome and unseen per profile and id in memory. |

## Requests and capture

[The permission prompt](../../engine/ararat/ararat_permission_prompt.cc) and [main.swift](../../macos/Sources/Ararat/main.swift) bind the answer and capture to the requesting page.

```mermaid
stateDiagram-v2
    [*] --> Waiting : request
    Waiting --> Visible : focused and previous dialog closed
    Waiting --> [*] : navigation completes
    Visible --> [*] : answer or Escape or document replaced
```

```mermaid
stateDiagram-v2
    [*] --> Selecting : region
    Selecting --> [*] : Escape
    Selecting --> Pending : release
    [*] --> Pending : full page
    Pending --> [*] : valid PNG or failure toast
```

## Profile results

DownloadsModel computes progress from the sum of clamped received bytes divided by the sum of totals. An unknown total gives indeterminate progress or zero if all paused. Problems take priority over successes. Restored rows start seen. A changed outcome can mark them again.

```mermaid
stateDiagram-v2
    [*] --> Running : start
    Running --> Paused : pause
    Paused --> Running : resume
    Running --> Interrupted : state 3
    Interrupted --> Running : resume offered and used
    Running --> Blocked : review required
    Blocked --> Complete : keep and finish
    Blocked --> [*] : discard
    Running --> Complete : state 1
    Running --> Cancelled : cancel
    Paused --> Cancelled : cancel
    Cancelled --> [*] : remove
    Interrupted --> [*] : remove
    Complete --> [*] : remove
```

```mermaid
stateDiagram-v2
    [*] --> Seen : restored or no result
    [*] --> Unseen : new terminal result
    Seen --> Unseen : changed result
    Unseen --> Seen : either list opens in profile
    Unseen --> [*] : item removed or session ends
    Seen --> [*] : item removed or session ends
```
