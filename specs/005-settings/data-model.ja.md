# 設定のデータモデル

[English](data-model.md) · [設計](plan.ja.md) · [システム全体のER図](../../docs/system-erd.ja.md)

ワークスペースは`core/ararat-core/src/storage.rs`，同期状態は同ディレクトリの`sync/store.rs`に従う．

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

表と列の追加や変更はない．この図ではrecordsだけがWITHOUT ROWIDを使う．部分一意索引profile_binding_idの対象はrecords(body) WHERE kind = 'profile_binding'である．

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

スキーマの変更はない．設定画面は同期サービスからグループの識別情報と停止状態を取得する．複製処理，鍵，チェックポイントの内部表は[システム全体のER図](../../docs/system-erd.ja.md)に示す．

## 項目と管理元

| 表示 | 取得元と保持期間 |
| --- | --- |
| テーマ，ジェスチャ，既定値 | [model.rs](../../core/ararat-core/src/model.rs)の`records.body`で種類は`settings`，IDは`workspace`．`theme`，`space_scroll_direction`，`site_defaults`，`privacy`，`new_tab_row_shown`，`tooltips_shown`を参照する．記録がなければ既定値を使う． |
| スペースとプロファイル | `records.body`の`space`から`title`と`profile`を読む．端末内ではディレクトリで識別し，`profile_binding`で論理IDに対応付ける．削除時には`profile_deletion_revision.revision`を照合する． |
| ダウンロード，ショートカット，期間 | `records.body`の`download_device`はこのMacの`directory`と`ask_where_to_save`を保持する．`records.id`には`key_binding`ならコマンド，`archive_after`ならプロファイルを使う． |
| 同期 | `journal.seq`が同期対象の変更順を示す．`sync_configuration.scope`でグループと端末を識別する．`paused`がNULL以外なら停止理由を含む． |
| 検索エンジン，例外，拡張機能，ログイン情報 | Chromiumのプロファイル別サービスから取得する．例外にはオリジンも必要である．SettingsModel.swiftが選択中のプロファイルとインストール中のIDを保持する． |
| 画面遷移 | SettingsModel.swiftが履歴，位置，強調する行を管理する．SettingsPasswords.swiftが絞り込みと編集状態を保持する．窓の履歴が残っても閉じるとPasswordsは再施錠する． |

## パスワードと削除

SettingsPasswords.swiftでは編集画面を離れる操作と変更したパスワードを隠す操作を分ける．SettingsProfiles.swiftはプロファイル削除の進捗を表示する．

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

## インストール，同期，更新

SettingsExtensions.swift，SyncSettingsPane.swift，SettingsAbout.swiftで各操作の状態を表示する．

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
