# Sidebar records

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

No tables or columns added or changed. Edits update records and append eligible changes to journal.

[System ERD](../../docs/system-erd.md) and [storage.rs](../../core/ararat-core/src/storage.rs) agree. `records` uses `WITHOUT ROWID` and the partial unique index `profile_binding_id` on `records(body) WHERE kind = 'profile_binding'`. The dotted line matches keys even though a record can disappear.

| View | Source in [model.rs](../../core/ararat-core/src/model.rs) by records.kind and records.body |
|---|---|
| Dock and sections | `space` · title, icon, order, look, pinned, today, favorites |
| Rows | `item` · membership.parent and membership.order give depth and order. kind identifies folders, splits and tabs (Tab.url, Tab.saved_title). title and lifecycle determine the label and available actions. |
| Selection | `window` · shown_space, selected, sidebar_width. Resolve selected ancestors before hiding descendants. |
| Disclosure | `folder_state`, `section_state` · boolean body keyed by item or space ID. Missing means expanded. |
| Live indicators | Derive loading, crash, audio and unread marks from engine events and visibility. See EngineAdapter.swift and SidebarRowView.swift. |

[edit.rs](../../core/ararat-core/src/edit.rs) governs these sidebar actions. Undo checks the archived item and lifecycle_changed_at against the batch. After five seconds the offer expires and the item stays archived.

```mermaid
stateDiagram-v2
    [*] --> Open : Open tab
    Open --> Unloaded : Close loaded pin
    Unloaded --> Open : Select saved page
    Unloaded --> Archived : Archive unloaded pin
    Open --> Archived : Archive Tab in Today
    Open --> Archived : Clear Today
    Archived --> Unloaded : Undo unchanged Today item within 5 s
    Archived --> [*] : Leave sidebar
```

```mermaid
stateDiagram-v2
    [*] --> Expanded : Default folder or pinned section
    Expanded --> Collapsed : Release disclosure
    Collapsed --> Expanded : Release disclosure again
    Collapsed --> Temporary : Drag over folder with tabs for 600 ms
    Temporary --> Collapsed : Cancel drag or reject drop
    Temporary --> Collapsed : Drag outside past the refold threshold
    Temporary --> Expanded : Accepted drop inside the folder
```
