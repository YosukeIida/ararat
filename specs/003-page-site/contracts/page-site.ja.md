# ページとサイトの操作の契約

[English](page-site.md) · [モデル](../data-model.ja.md) · [Play](../mock/index.html#Host)

| 要件 | 操作の結果 |
|---|---|
| FR-001 | 長いホストの先頭16ptをぼかす．IPv6の角括弧とファイル名の先頭を保つ．埋め込みデータはdata:だけを示す．編集でアドレスを開き，コピーではフォーカスを保つ． |
| FR-002 | ホストに64ptを確保し，固定した操作は一括で高さ32ptの行に移す．両メニューでポリシーを守る．SQ-7に従い固定解除後もSite controlsから実行できる． |
| FR-003 | タブごとに幅340pt以下で1件ずつ表示する．要求元のペインだけを通常は6%，ダーク時は25%暗くする．Returnで許可せず，Escで閉じる． |
| FR-004 | 明示した設定だけをリセットする．拒否時は元の値を保つ．Websitesの例外か一覧を開く．証明書チェーンがあるときだけ証明書を開ける． |
| FR-005 | 幅262ptのパネルで範囲とページ全体を選べる．選択範囲はフォーカス中のペインに限る．キャンセルは無通知とし，結果は1回だけ通知する． |
| FR-006 | 視差効果を減らすと1.10秒の移動を省く．クリックか0.2秒の滞留で幅240pt，高さ48ptの行を新着順に開く．再開できる中断も含む．どちらの一覧でも同じプロファイルの印だけを消す． |
| FR-007 | 提示された操作と判明した進捗を示す．完了して開けるファイルが存在するときだけドラッグできる．KeepとDiscardはエンジンの選択肢に従う． |
| FR-008 | 名前か元のURLで検索する．行間隔は56ptとし，264pt未満でファイル名を操作から分ける．一致した状態1〜3のうち削除可能な記録だけを消す．プライベートの一覧にはLibraryの代わりにClear Allを置く． |

## 窓からの呼び出し

[main.swift](../../../macos/Sources/Ararat/main.swift)が[EngineAdapter.swift](../../../macos/Sources/AraratKit/EngineAdapter.swift)とAppKitをつなぐ．塗りつぶした矢印は同期要求，開いた矢印は非同期イベント，破線は戻り値を示す．画面側に追加のタイムアウトはない．滞留と移動の時間は表示だけに使う．

### アドレスとページの提案

```mermaid
sequenceDiagram
    Window->>Engine: Read focused page and actions
    Engine-->>Window: Live URL and offers or unavailable
    alt Copy with URL
        Window->>Pasteboard: Write address
    else No URL
        Window->>Window: Disable copy
    else Extension or password offer
        Window->>Engine: Request action for this tab
        Engine--)Window: Popup or sheet or unavailable
    else Translate
        Window-)Translation: Request translation
        Translation--)Window: Translated page or failure
    end
```

### 権限と証明書

[SiteControlsPopover.swift](../../../macos/Sources/AraratUI/SiteControlsPopover.swift)はシステムのシートを開く前にポップオーバーを閉じる．

```mermaid
sequenceDiagram
    Engine-)Window: Request permission for a document
    Window-)Engine: Answer or dismiss
    Window->>Engine: Change site choice
    Engine-->>Window: Refresh or retain on rejection
    alt Certificate chain available
        Window->>SecurityInterface: Present certificate sheet
        SecurityInterface--)Window: Sheet ended
    else Missing chain
        Window->>Window: Disable certificate action
    end
```

### 撮影

```mermaid
sequenceDiagram
    Window-)Engine: Document and top-left region or full page
    Engine--)Window: PNG or error
    alt Decodable image
        Window->>Pasteboard: Clear and write PNG
        Window->>Window: Screenshot copied
    else Missing or invalid image
        Window->>Window: Size warning or capture failure
    end
```

### ダウンロード

[DownloadsModel.swift](../../../macos/Sources/AraratKit/DownloadsModel.swift)は実行直前に操作の可否を確かめる．

```mermaid
sequenceDiagram
    Engine-)Window: Profile snapshot
    alt Offered command
        Window->>Engine: Action and item id
        Engine-->>Window: Accepted or rejected
        Engine-)Window: Refresh on change
    else Stale command
        Window->>Window: Reject without dispatch
    else Drag
        Window->>FileManager: Check completed file
        FileManager-->>Window: Exists or suppress drag
    end
```
