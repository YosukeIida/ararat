# Look and import data model

[日本語](data-model.ja.md) · [Plan](plan.md) · [System ERD](../../docs/system-erd.md)

```mermaid
erDiagram
    records {
        TEXT kind PK "NOT NULL"
        TEXT id PK "NOT NULL"
        TEXT body "NOT NULL"
    }
    journal {
        INTEGER seq PK "NOT NULL AUTOINCREMENT"
        TEXT kind "NOT NULL"
        TEXT id "NOT NULL"
        TEXT body "NULL"
    }
    records |o..o{ journal : "kind, id"
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class records ararat
    class journal ararat
```

No tables or columns change. [storage.rs](../../core/ararat-core/src/storage.rs) defines `records` WITHOUT ROWID and the partial unique index `profile_binding_id` on `records(body) WHERE kind = 'profile_binding'`. The dotted line matches a change to a possibly deleted record.

## Fields and sources

[Record](../../core/ararat-core/src/model.rs) defines stored values. [OnboardingModel.swift](../../macos/Sources/AraratUI/OnboardingModel.swift) holds a visit in memory.

| Field | Source |
|---|---|
| Space | `records.id` and `records.body` for `space` give the ID, `title`, `profile` and optional `look`. Match the Arc space ID and profile directory together for a repeat. |
| Look | `look.colors` holds one to three RGB points with x and y. `opacity`, `grain`, `glass` and `appearance` control the sidebar. Reset clears `look`. The editor starts at 55% transparency and 5% grain. |
| Workspace | `records.body` carries items, folders, profile names and bindings, shortcuts and routing rules. `journal.seq` orders changes. History and passwords stay in Chromium profiles outside this ERD. |
| Preview and choices | Derive names and pinned counts from Arc files. A matching space clears Workspace initially. The user selects categories and a default request. Ignore stale check replies. |
| Report | Derive six counts from this import and `imported_rules`. Omit the summary without Workspace. Append nonzero exceptions and per-profile outcomes. No result survives quitting. |

## Editing a Look

[LookEditorModel.swift](../../macos/Sources/AraratUI/LookEditorModel.swift) keeps preview and saved state separate. Confirming is the approved SQ-5 step.

```mermaid
stateDiagram-v2
    [*] --> Editing : open space
    Editing --> Preview : begin gesture
    Preview --> Editing : dismiss and discard
    Preview --> Saving : release
    Editing --> Saving : preset or reset
    Editing --> Confirming : SQ-5 apply to all
    Confirming --> Editing : cancel
    Confirming --> Saving : confirm
    Saving --> Editing : save or restore failed space
    Editing --> [*] : close
```

## Visit and visibility

[OnboardingWindow.swift](../../macos/Sources/AraratUI/OnboardingWindow.swift) hides progress. [ArcImport.swift](../../macos/Sources/Ararat/ArcImport.swift) reuses the controller until dismissal.

```mermaid
stateDiagram-v2
    [*] --> Choices : either entry
    Choices --> Checking : import selected categories
    Checking --> Unavailable : missing app or invalid sidebar
    Unavailable --> Choices : retry discovery
    Unavailable --> Checking : retry files
    Unavailable --> [*] : start without import
    Choices --> [*] : close
    Checking --> DefaultChoice : validated
    DefaultChoice --> [*] : close
    DefaultChoice --> Running : set as default or not now
    Running --> Stopped : write failure
    Stopped --> Running : retry captured input
    Stopped --> [*] : close or start without import
    Running --> Report : complete or partial
    Report --> [*] : continue or close
```

```mermaid
stateDiagram-v2
    [*] --> Visible : start work
    Visible --> Hidden : close progress
    Hidden --> Visible : reopen during work
    Hidden --> Retained : finish or stop while hidden
    Retained --> Result : reopen from either entry
    Visible --> Result : finish or stop
    Result --> Visible : retry stopped write
    Result --> [*] : dismiss result
```
