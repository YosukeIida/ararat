# サイドバーで使うレコード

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

追加・変更する表と列はない．編集でrecordsを更新し，同期対象の変更をjournalに追記する．

[全体ERD](../../docs/system-erd.ja.md)と[storage.rs](../../core/ararat-core/src/storage.rs)は一致する．`records`には`WITHOUT ROWID`と，`records(body) WHERE kind = 'profile_binding'`に対する部分一意インデックス`profile_binding_id`を使う．点線はキーの対応を示し，元の行が消えても履歴は残る．

| 表示 | [model.rs](../../core/ararat-core/src/model.rs)のrecords.kindとrecords.bodyによる取得元 |
|---|---|
| ドックと各区分 | `space` · title，icon，order，look，pinned，today，favorites |
| 行 | `item` · membership.parentとmembership.orderから深さと順序を求める．kindでフォルダ，分割，タブ（Tab.url，Tab.saved_title）を区別し，titleとlifecycleから表示名と操作を決める． |
| 選択 | `window` · shown_space，selected，sidebar_width．子孫を隠す前に選択項目の祖先を求める． |
| 開閉 | `folder_state`，`section_state` · 項目またはスペースのIDをキーとする真偽値．未設定なら展開する． |
| 状態の印 | 読み込み，クラッシュ，音声，未読はエンジンの通知と表示状況から求める．EngineAdapter.swiftとSidebarRowView.swiftを参照． |

[edit.rs](../../core/ararat-core/src/edit.rs)が次の操作を処理する．Undoはアーカイブした項目とlifecycle_changed_atを一括処理時の記録と照合する．5秒後に案内が消えても項目はアーカイブに残る．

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
