# ページの選択とダウンロード結果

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

表と列の追加や変更はない．recordsから保存済みの選択情報を参照する．

[English](data-model.md) · [全体のERD](../../docs/system-erd.ja.md) · [操作の契約](contracts/page-site.ja.md)

[storage.rs](../../core/ararat-core/src/storage.rs)はrecordsをWITHOUT ROWIDで定義する．一意インデックスprofile_binding_idはkind = 'profile_binding'の行のrecords(body)を対象とする．Chromiumは独自にプロファイルのデータを管理する．

| 値 | 出どころと範囲 |
|---|---|
| 窓 | [model.rs](../../core/ararat-core/src/model.rs)の種別ごとのrecords.bodyを読む．windowのshown_spaceとselectedが保存済みのスペースと項目を指す．spaceのprofileとitemのprofile_idからプロファイルを確認する． |
| URL | [URLFieldContent.swift](../../macos/Sources/AraratUI/URLFieldContent.swift)が表示値を作る．コピーにはフォーカス中のページの実際のURLを使う． |
| 文書 | [EngineAdapter.swift](../../macos/Sources/AraratKit/EngineAdapter.swift)から文書，オリジン，選択肢，証明書チェーン，拡張機能の操作を取得する．固定はプロファイル単位，バッジはフォーカス中のタブ単位である． |
| 転送 | [DownloadsModel.swift](../../macos/Sources/AraratKit/DownloadsModel.swift)がid，profile，name，url，path，start，received，total，state，paused，running，restored，status，actionsを読む．DownloadResultsはプロファイルとidごとに結果と未確認フラグをメモリに保持する． |

## 要求と撮影

[権限の要求画面](../../engine/ararat/ararat_permission_prompt.cc)と[main.swift](../../macos/Sources/Ararat/main.swift)で回答と撮影の対象ページを確認できる．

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

## プロファイルごとの結果

DownloadsModelは受信量を各ファイルの0から総量までに収め，受信量の合計を総量の合計で割る．総量が不明なら進捗は不定とし，全件が一時停止中なら0とする．問題の印を完了の印より優先する．復元した行は確認済みで始まり，結果が変わると再び印が付くことがある．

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
