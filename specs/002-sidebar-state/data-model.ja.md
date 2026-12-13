# 窓とプロファイルの記録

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

表と列の追加・変更はない．[全体のERD](../../docs/system-erd.ja.md) · [English](data-model.md)

[storage.rs](../../core/ararat-core/src/storage.rs)のrecordsはWITHOUT ROWIDで，kind = 'profile_binding'のときにrecords(body)に一意索引profile_binding_idがある．対象の変更をjournalに追記する．同期中の一括削除では[sync/store.rs](../../core/ararat-core/src/sync/store.rs)が確認済みの項目IDをordinal順に固定し，検証と準備の進捗をverifiedとstagedに記録する．元の項目は既に消えている場合がある．

| 項目 | 出どころと規則 |
|---|---|
| 窓 | [model.rs](../../core/ararat-core/src/model.rs)のrecords.bodyのうちwindowのshown_space，selected，departure_selections，sidebar_width，sidebar_hiddenを使う．選択なしも復元する． |
| スペースと分割 | spaceのprofile，look，favoritesを使う．membership.parentが同じitemをmembership.order順に並べる．Splitのorientationとwidth_factorsで枠を決め，選択した子にフォーカスを置く． |
| アーカイブ | itemのlifecycle，lifecycle_changed_atとarchiveのprofile，source，source_today，groupを使う．まとめたタブの件数で確認の要否を決める． |
| 履歴削除 | history_purgeは依頼IDごとにプロファイル，項目，changed_atを持つ．history_profileは項目とプロファイルを対応付ける．プロファイルごとに失敗したIDから閉じたIDを除いて警告の有無を決める． |
| 一時状態 | [SidebarState.swift](../../macos/Sources/AraratUI/SidebarState.swift)が左端の滞在時間と表示状態を持つ．[SidebarContainerView.swift](../../macos/Sources/AraratUI/SidebarContainerView.swift)が全画面に入る前の状態を控える．検索，ヒント，ドラッグの複製とメニューの追跡は画面内で扱う． |

各遷移の担当は[画面の契約](contracts/sidebar-state.ja.md)に示す．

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
