# Settings data model

[日本語](data-model.ja.md) · [Plan](plan.md) · [System ERD](../../docs/system-erd.md)

The workspace excerpt follows `storage.rs`. The sync status excerpt follows `sync/store.rs`. Both live under `core/ararat-core/src`.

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

No tables or columns change. Only records uses WITHOUT ROWID here. The partial unique index profile_binding_id covers records(body) WHERE kind = 'profile_binding'.

```mermaid
erDiagram
    direction LR
    sync_configuration {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        TEXT scope "NOT NULL"
        TEXT clock "NOT NULL"
        TEXT paused "NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_configuration ararat
```

No schema changes. The pane reads group identity and pause status through the sync service. The [system ERD](../../docs/system-erd.md) covers internal replication, keys and checkpoints.

## Fields and owners

| Display | Source and lifetime |
| --- | --- |
| Theme, gestures, defaults | `records.body`, kind `settings`, id `workspace` in [model.rs](../../core/ararat-core/src/model.rs). Fields include `theme`, `space_scroll_direction`, `site_defaults`, `privacy`, `new_tab_row_shown`, `tooltips_shown`. Missing record uses defaults. |
| Space and profile | `space` in `records.body` supplies `title` and `profile`. The directory identifies the local profile. `profile_binding` maps it to a logical ID. Check deletion against `profile_deletion_revision.revision`. |
| Downloads, shortcuts, interval | In `records.body`, `download_device` holds `directory` and `ask_where_to_save` on this Mac. A `key_binding` is keyed by command and `archive_after` by profile in `records.id`. |
| Sync | `journal.seq` orders eligible changes. `sync_configuration.scope` identifies the group and device. A non-null `paused` holds the reason. |
| Engine, overrides, extensions, sign-ins | Chromium profile services. An exception also needs the origin. SettingsModel.swift keeps the current profile and pending install ID. |
| Navigation | SettingsModel.swift owns history, index and highlight. SettingsPasswords.swift holds the filter and editor state. Closing locks Passwords even when the window retains history. |

## Passwords and deletion

SettingsPasswords.swift separates leaving the editor from hiding one changed field. SettingsProfiles.swift shows profile deletion progress.

```mermaid
stateDiagram-v2
    [*] --> Passwords : open
    Passwords --> Loading : unlock
    Loading --> Denied : refused
    Denied --> Loading : retry
    Loading --> Saved : success
    Loading --> Empty : no entries
    Empty --> AddEmpty : add
    Saved --> Add : add
    Saved --> Detail : select
    Detail --> Saved : Back
    Detail --> Edited : edit
    Edited --> DiscardEdited : Back
    DiscardEdited --> Edited : Keep Editing
    DiscardEdited --> Saved : Discard
    Edited --> Updated : save
    Edited --> Discard : Hide
    Discard --> NameOnly : discard password
    NameOnly --> Updated : save
    Updated --> PasswordBack : leave and lock
    AddEmpty --> Empty : Back to empty list
    Add --> Saved : Back to populated list
    Add --> AddFilled : enter
    AddFilled --> Added : save
    AddFilled --> DiscardAddFilled : Cancel or Back
    DiscardAddFilled --> AddFilled : Keep Editing
    DiscardAddFilled --> Saved : Discard
    Added --> PasswordBack : leave and lock
    Saved --> PasswordBack : leave and lock
    Empty --> PasswordBack : leave and lock
    PasswordBack --> [*] : locked
```

```mermaid
stateDiagram-v2
    [*] --> Unused : select unused profile
    Unused --> DeleteProfile : request
    DeleteProfile --> Unused : cancel
    DeleteProfile --> Preparing : confirm
    Preparing --> Waiting : active downloads
    Waiting --> Closing : downloads finish
    Waiting --> Cancelled : cancel
    [*] --> Blocked : pending deletion
    Blocked --> Cancelling : Cancel Deletion
    Cancelling --> Kept : acknowledged
    Kept --> [*] : retain remaining data
    Cancelled --> [*] : keep profile
    Closing --> Cancelled : stay on page
    Deleting --> DeleteFailed : error
    DeleteFailed --> Deleting : retry
    Closing --> Deleting : closed
    Deleting --> Deleted : complete
    Deleted --> [*] : refresh
```

## Installation, sync and updates

SettingsExtensions.swift, SyncSettingsPane.swift and SettingsAbout.swift present these independent operations.

```mermaid
stateDiagram-v2
    [*] --> EmptyExtensions : load profile
    EmptyExtensions --> Installing : Install
    Installing --> InstallFailed : failure
    InstallFailed --> Installing : retry
    Installing --> Installed : complete
    Installed --> [*] : refresh
```

```mermaid
stateDiagram-v2
    [*] --> Sync : open
    Sync --> Create : create group
    Create --> Provision : deployment details
    Provision --> Proof : export
    Proof --> Merge : import signed proof
    Sync --> PairJoin : join
    PairJoin --> PairWait : submit
    PairWait --> PairCancelled : cancel
    PairCancelled --> Sync : return
    PairWait --> Merge : approved
    Sync --> Recover : enter phrase
    Recover --> RecoveryFilled : enter details
    RecoveryFilled --> ReviewDevices : review
    ReviewDevices --> Recovery : review devices
    Recovery --> ConflictMerge : confirm recovery
    ConflictMerge --> Choice : Keep Both
    Choice --> Merge : review mapping
    Merge --> Later : defer
    Later --> Merge : review
    Merge --> Devices : approve
    Devices --> Paused : interrupted
    Paused --> [*] : close with local edits retained
    Devices --> [*] : close
```

```mermaid
stateDiagram-v2
    [*] --> About : open
    About --> Checking : check
    Checking --> Failed : error
    Failed --> Checking : retry
    Checking --> Current : no update
    Current --> Checking : check again
    Checking --> Incompatible : incompatible
    Incompatible --> [*] : close
    Checking --> Available : found
    Available --> Download : start
    Download --> Ready : prepared
    Ready --> [*] : restart
```
