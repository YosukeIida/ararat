# Ararat system-wide ERD

[日本語](system-erd.ja.md)

This is the canonical system-wide ERD for feature plans. It covers the 19 persistent SQLite tables and 51 columns that `ararat-core` creates in the workspace database. [Workspace storage](../core/ararat-core/src/storage.rs) defines the first three tables. [Sync storage](../core/ararat-core/src/sync/store.rs) defines the other 16. Sync creates `sync_journal_cursor` on demand. Chromium profile databases and the sync relay are outside this scope.

SQLite also creates `sqlite_sequence` to track `AUTOINCREMENT` values. The count of 19 excludes this internal table.

## Reading guide

For a feature plan, copy the tables it reads or changes, including the attribute lines, quoted constraints, and applicable `classDef` and `class` lines. Copy a relationship when you include both ends. Keep the index and table options with their tables. For a field inside `records.body`, identify the record kind and JSON field using [Record](../core/ararat-core/src/model.rs).

When copying `sync_outbox`, keep the table-level `CHECK` in the `blob` annotation. It requires `name` and `blob` to be NULL together or both present.

Both `sync_clear.item` and `sync_selected.former` correspond to `records.id` where `kind = 'item'`. The item may already be gone. These matches span separate diagrams, so they have no connecting lines.

| Mark | Meaning |
| --- | --- |
| Blue border, `ararat` | Ararat table with its physical SQLite name |
| Dotted line (`..`) | Logical match within Ararat. A current record can have zero or more journal entries. Each entry matches at most one current record by `(kind, id)` because deletion removes the current row. SQLite declares no foreign keys. |
| Amber border, `chromium`, prefix `chromium_` | Reserved for future Chromium tables. Use `chromium_<database>_<table>` as the diagram ID and show the physical name as the label. |
| Solid line (`--`) labeled `profile_ref` | Reserved for a verified lookup by Ararat in a Chromium profile. For this label, the lookup convention overrides Mermaid's usual identifying relationship. |

Use this class for future Chromium tables.

```text
classDef chromium fill:#fef3c7,stroke:#b45309,color:#78350f
```

`PK` marks each component of the primary key in declaration order. `UK` marks a unique column. Quoted notes describe stored values. An `INTEGER PRIMARY KEY` aliases the rowid and always stores an integer. Inserting NULL asks SQLite to assign the key. A key checked against 1 allows at most one row.

The tables `records`, `sync_log`, `sync_selected`, `sync_previous_local`, `sync_pair_anchor`, and `sync_local_key` use `WITHOUT ROWID`. The remaining tables use rowids.

## Workspace and change history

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
    profile_deletion_revision {
        INTEGER id PK "NOT NULL CHECK (id = 1)"
        INTEGER revision "NOT NULL"
    }
    records |o..o{ journal : "kind, id"
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class records ararat
    class journal ararat
    class profile_deletion_revision ararat
```

The partial unique index `profile_binding_id` applies to `records(body) WHERE kind = 'profile_binding'`.

| Table | Column | Meaning |
| --- | --- | --- |
| `records` | `kind` | Record type that determines how to decode the body |
| `records` | `id` | Key within the type, such as the directory for `profile_binding` |
| `records` | `body` | Current JSON value, such as the logical profile ID for `profile_binding` |
| `journal` | `seq` | Append order of journal entries |
| `journal` | `kind` | Type of the changed record. The journal includes a subset of the record types eligible for sync. |
| `journal` | `id` | Key of the changed record within its type |
| `journal` | `body` | JSON value at the time of the write, or SQL NULL for a deletion |
| `profile_deletion_revision` | `id` | Singleton key (1) |
| `profile_deletion_revision` | `revision` | Each committed profile deletion step (`Begin`, `Cancel`, or `Finish`) increments this counter. The store rejects writes based on an older value. |

## Sync settings and time

```mermaid
erDiagram
    direction LR
    sync_configuration {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        TEXT scope "NOT NULL"
        TEXT clock "NOT NULL"
        TEXT paused "NULL"
    }
    sync_time {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        BLOB sample "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_configuration ararat
    class sync_time ararat
```

| Table | Column | Meaning |
| --- | --- | --- |
| `sync_configuration` | `only_row` | Singleton key (1) |
| `sync_configuration` | `scope` | Sync group, generation, base digest, epoch, genesis hash, and device as JSON |
| `sync_configuration` | `clock` | Last saved sync clock as JSON (milliseconds, counter, device) |
| `sync_configuration` | `paused` | Pause reason, or NULL when no pause is recorded |
| `sync_time` | `only_row` | Singleton key (1) |
| `sync_time` | `sample` | Relay time in milliseconds and the corresponding local boot ID and monotonic reading as JSON |

## Outgoing edits

```mermaid
erDiagram
    sync_outbox {
        INTEGER ordinal PK "NOT NULL AUTOINCREMENT"
        BLOB intent "NOT NULL"
        TEXT status "NOT NULL DEFAULT 'queued'"
        BLOB name "NULL"
        BLOB blob "NULL CHECK ((name IS NULL) = (blob IS NULL))"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_outbox ararat
```

| Table | Column | Meaning |
| --- | --- | --- |
| `sync_outbox` | `ordinal` | Dispatch order, oldest first |
| `sync_outbox` | `intent` | JSON array of edits in one pending batch or review group. The first edit of a review group records the failed key, batch lengths, shared input digest, build number and whether the item is gone |
| `sync_outbox` | `status` | Send state (`queued`, `sealed`, `uncertain`, `accepted`, `large`, `dependent`, `blocked`, `review`) |
| `sync_outbox` | `name` | Object name from the sealed header, or NULL before sealing |
| `sync_outbox` | `blob` | Sealed bytes for transmission or retry, or NULL before sealing |

## Log and checkpoint

```mermaid
erDiagram
    direction LR
    sync_log {
        BLOB coordinate PK "NOT NULL"
        BLOB digest "NOT NULL"
        BLOB payload "NOT NULL"
        BLOB raw "NOT NULL"
    }
    sync_journal_cursor {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        INTEGER seq "NOT NULL"
    }
    sync_checkpoint {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        BLOB checkpoint "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_log ararat
    class sync_journal_cursor ararat
    class sync_checkpoint ararat
```

| Table | Column | Meaning |
| --- | --- | --- |
| `sync_log` | `coordinate` | 48-byte key in epoch, device, sequence order |
| `sync_log` | `digest` | Digest of the batch at this coordinate |
| `sync_log` | `payload` | Encoded log used to rebuild sync state |
| `sync_log` | `raw` | Original batch bytes, empty when unavailable at installation |
| `sync_journal_cursor` | `only_row` | Singleton key (1) |
| `sync_journal_cursor` | `seq` | Last journal sequence allocated when verified records were installed, or 0 for an empty journal |
| `sync_checkpoint` | `only_row` | Singleton key (1) |
| `sync_checkpoint` | `checkpoint` | JSON tuple of epoch, checkpoint hash, clock, and stream heads used to seed replay |

## Writer and pairing

```mermaid
erDiagram
    direction LR
    sync_anchor {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        BLOB pins "NOT NULL"
    }
    sync_fence {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        TEXT reason "NOT NULL"
    }
    sync_pair_anchor {
        BLOB rendezvous PK "NOT NULL"
        BLOB device "NOT NULL"
        BLOB target "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_anchor ararat
    class sync_fence ararat
    class sync_pair_anchor ararat
```

| Table | Column | Meaning |
| --- | --- | --- |
| `sync_anchor` | `only_row` | Singleton key (1) |
| `sync_anchor` | `pins` | JSON copy of the group, epoch, roster revision and hash, base, stream heads, writer ID, and generation. The store checks it against independent storage. |
| `sync_fence` | `only_row` | Singleton key (1) |
| `sync_fence` | `reason` | Reason for barring the current writer from syncing |
| `sync_pair_anchor` | `rendezvous` | Pairing invitation ID |
| `sync_pair_anchor` | `device` | Digest of the candidate device's signing public key |
| `sync_pair_anchor` | `target` | Encoded admission target pinned to the invitation and device |

## Clearing the archive

```mermaid
erDiagram
    direction LR
    sync_clear {
        INTEGER ordinal PK "NOT NULL"
        TEXT item UK "NOT NULL"
    }
    sync_clear_cursor {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        INTEGER verified "NOT NULL"
        INTEGER staged "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_clear ararat
    class sync_clear_cursor ararat
```

| Table | Column | Meaning |
| --- | --- | --- |
| `sync_clear` | `ordinal` | Position in the fixed list of archive items to delete |
| `sync_clear` | `item` | ID of an archive item targeted for deletion |
| `sync_clear_cursor` | `only_row` | Singleton key (1) |
| `sync_clear_cursor` | `verified` | Last saved ordinal through which sync confirms deletion, initially 0 |
| `sync_clear_cursor` | `staged` | Last ordinal staged for deletion, initially 0 |

## Page recovery and local copies

```mermaid
erDiagram
    sync_selected {
        TEXT former PK "NOT NULL"
        BLOB page "NOT NULL"
    }
    sync_previous_local {
        BLOB revision PK "NOT NULL"
        BLOB records "NOT NULL"
        BLOB intents "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_selected ararat
    class sync_previous_local ararat
```

| Table | Column | Meaning |
| --- | --- | --- |
| `sync_selected` | `former` | Original item ID of a selected page |
| `sync_selected` | `page` | The complete `Item` and a list of window IDs, saved as JSON to recreate the page if it disappears |
| `sync_previous_local` | `revision` | Approval or roster digest identifying the replacement |
| `sync_previous_local` | `records` | JSON snapshot of local `records` rows before replacement |
| `sync_previous_local` | `intents` | JSON array of previous outbox intent bytes in send order |

## Initial publication

```mermaid
erDiagram
    direction LR
    sync_initial_publish {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        BLOB body "NOT NULL"
    }
    sync_initial_edit {
        INTEGER ordinal PK "NOT NULL"
        BLOB body "NOT NULL"
    }
    sync_local_key {
        TEXT kind PK "NOT NULL"
        TEXT id PK "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_initial_publish ararat
    class sync_initial_edit ararat
    class sync_local_key ararat
```

| Table | Column | Meaning |
| --- | --- | --- |
| `sync_initial_publish` | `only_row` | Singleton key (1) |
| `sync_initial_publish` | `body` | JSON state for resuming publication, including the preview, choices, lease, cursor, and backup path |
| `sync_initial_edit` | `ordinal` | Replay order for edits made during initial publication |
| `sync_initial_edit` | `body` | JSON array of edits to remap when installing the merged workspace |
| `sync_local_key` | `kind` | Sync key type excluded from publication for this ID |
| `sync_local_key` | `id` | ID kept local during initial merge or recovery of an ambiguous unbound destination |
