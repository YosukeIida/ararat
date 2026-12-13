# Window and profile records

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
    sync_clear {
        INTEGER ordinal PK "NOT NULL"
        TEXT item UK "NOT NULL"
    }
    sync_clear_cursor {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        INTEGER verified "NOT NULL"
        INTEGER staged "NOT NULL"
    }
    records |o..o{ journal : "kind, id"
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class records ararat
    class journal ararat
    class sync_clear ararat
    class sync_clear_cursor ararat
```

No tables or columns added or changed. [English source ERD](../../docs/system-erd.md) · [日本語](data-model.ja.md)

[storage.rs](../../core/ararat-core/src/storage.rs) keeps records WITHOUT ROWID and a unique index profile_binding_id on records(body) WHERE kind = 'profile_binding'. Eligible changes append to journal. [sync/store.rs](../../core/ararat-core/src/sync/store.rs) freezes confirmed item IDs by ordinal and tracks verified and staged positions only for synced clearing. An item can already be gone.

| Field | Source and rule |
|---|---|
| Window | [model.rs](../../core/ararat-core/src/model.rs), records.body for window · shown_space, selected, departure_selections, sidebar_width, sidebar_hidden. Preserve an explicit empty selection. |
| Space and split | space.profile, look and favorites. Order item children by membership.order under membership.parent. Split.orientation and width_factors determine the frames. The selected member determines focus. |
| Archive | item.lifecycle, lifecycle_changed_at and archive.{profile, source, source_today, group}. Group tabs before counting them for confirmation. |
| Purge | history_purge stores profile, item and changed_at under a request ID. history_profile maps an item to its profile. Derive visibility from failed IDs minus dismissed IDs per profile. |
| Temporary state | [SidebarState.swift](../../macos/Sources/AraratUI/SidebarState.swift) tracks dwell and mode. [SidebarContainerView.swift](../../macos/Sources/AraratUI/SidebarContainerView.swift) saves the pre-fullscreen state. Search, hints, drag copies and menu tracking stay local. |

The [contract](contracts/sidebar-state.md) identifies the owners of these transitions.

```mermaid
stateDiagram-v2
    [*] --> docked : New window
    docked --> hidden : Toggle with selection
    docked --> floating : Toggle without selection
    hidden --> floating : Edge dwell 150 ms or no selection
    floating --> floating : Mouse down or menu tracking
    floating --> hidden : Leave with selection
    hidden --> docked : Toggle
    floating --> docked : Toggle
    hidden --> Library : Shift Cmd L
    Library --> hidden : Exit without override
    Library --> docked : Keep docked
```

```mermaid
stateDiagram-v2
    [*] --> Window : Open
    Window --> Browser : Enter browser fullscreen
    Browser --> Edge : Dwell
    Edge --> Browser : Leave
    Browser --> Window : Restore on exit
    Edge --> Window : Restore on exit
    Window --> Page : Video fullscreen
    Page --> Window : Restore on exit
```

```mermaid
stateDiagram-v2
    [*] --> Space : Restore selection
    Space --> Tracking : Swipe
    Tracking --> Space : Reverse or settle
    Tracking --> Form : Release past last at 165 pt
    Space --> Form : New Space
    Form --> Space : Cancel
    Form --> Pending : Submit nonblank name
    Pending --> Form : Failure retains name
    Pending --> Space : Select new space
```

```mermaid
stateDiagram-v2
    [*] --> Row : Select tab
    Row --> Copy : Drag 3 pt
    Copy --> Expanded : Hover folder 600 ms
    Expanded --> Copy : Leave and refold
    Expanded --> Row : Drop inside
    Copy --> Row : Accept or return after refusal
    Copy --> Split : Drop on page half
    Split --> Split : Focus or resize
    Split --> Remote : Another window takes pane
    Remote --> Split : Reactivate or show unavailable
    Split --> Row : Separate
    Row --> Archived : Archive
    Archived --> Archived : Cancel or write failure
    Archived --> Row : Restore to eligible destination
    Archived --> [*] : Delete permanently
```

```mermaid
stateDiagram-v2
    [*] --> Queued : Record purge
    Queued --> Warning : Engine or acknowledgement fails
    Warning --> Warning : Retry fails
    Warning --> Dismissed : Dismiss current IDs
    Dismissed --> Dismissed : Same IDs fail again
    Dismissed --> Warning : New ID fails
    Queued --> [*] : Acknowledge success
    Warning --> [*] : Last request succeeds
    Dismissed --> [*] : Automatic retry succeeds
```
