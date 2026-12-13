# 保存する情報と画面を重ねている間の状態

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

表と列の追加や変更はない．図はアプリが使う保存先を示す．モックはデータベースを読まない．

[English](data-model.md) · [システム全体のER図](../../docs/system-erd.ja.md) · [操作の契約](contracts/command-overlay.ja.md)

[storage.rs](../../core/ararat-core/src/storage.rs) は records に WITHOUT ROWID を指定する．一意インデックス profile_binding_id の対象は records(body) WHERE kind = 'profile_binding' である．表では [レコードの種類](../../core/ararat-core/src/model.rs)と records.body の JSON の項目を示す．表示中の文書とプロファイルの閲覧履歴は Chromium が扱う．

| 値 | 出どころと範囲 |
|---|---|
| 窓 | window.shown_space，window.selected，window.history が表示するスペース，選択，最近使った項目を示す．space.profile で移動先を絞る． |
| タブ | item.title，item.kind，item.membership，item.lifecycle，item.archive が通常の行を表す．プライベート窓では同じプロファイルの最後の窓を閉じるまで一時的に行を共有する． |
| 移動先 | settings.little_window_open_in と settings.little_window_close_after が既定の動作を決める．little_window_device.remember_frame に従い little_window の x，y，width，height を再利用する．ページのポップアップは位置と大きさを保存しない． |
| 入力 | コマンドバーは入力，世代，選択した対象，プレビューを保持する．ページ内検索は検索語，件数，待機中のタイマーをページと要求IDに結び付ける． |
| 通知 | [ClearUndo](../../macos/Sources/Ararat/ClearUndo.swift) は窓ごとに最後の操作と世代を保持する．通知が替わっても取り消しまでの5秒は延びない． |
| 履歴削除 | history_purge はプロファイル，項目ID，変更時刻の組を保存する．警告を閉じても削除要求は残る． |

## 候補を確定する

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

## タブの切り替えとページ内検索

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

## ページの移動とプライベートセッションの終了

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

## 一括操作を取り消す

```mermaid
stateDiagram-v2
    [*] --> Offered : clear or archive below
    Offered --> MenuOnly : toast replaced
    MenuOnly --> Offered : newer batch
    Offered --> Offered : newer batch
    Offered --> [*] : Undo or five seconds
    MenuOnly --> [*] : Edit Undo or five seconds
```
