# コマンドバーと重ねる画面の操作の契約

[English](command-overlay.md) · [データモデル](../data-model.ja.md) · [Play](../mock/index.html#Home)

| 要件 | 画面で確かめる結果 |
|---|---|
| FR-001 | New Tab は移動時に行を作る．Edit URL と Focus Search は同じページを使う．⌘Return は移動先を新しいタブで開く．Esc で確定待ちを取り消す． |
| FR-002 | 重複するアドレスを除き，端末内の候補を最大5行，設定に応じて検索エンジンの候補を最大3行出す．クリックした行を実行する．更新後も矢印で選んだ対象を保ち，消えたら入力と先頭行に戻す． |
| FR-003 | 現在のタブか分割全体を除く最大5件を両方向に巡る．150 ms未満で離すと直接切り替える．それ以外はプレビュー，ファビコン，地球の順で使えるものを表示する．Esc で取り消す． |
| FR-004 | フォーカスのあるページの上端と右端から8 pt内側に検索欄を置く．空欄では両矢印を無効にする．件数は空欄で始め，250 ms後も検索中なら印を出す．0件なら赤い Not found を出して両方の矢印を無効にする． |
| FR-005 | 対象のページだけを再試行する．クラッシュ時には Reload を出す．通常の Today はアーカイブし，プライベートタブは閉じる．固定とお気に入りは保存したまま読み込みを解除する． |
| FR-006 | リンクごとに Little Window を開く．URL がなければ Open を無効にする．⌘L でその窓の URL を編集し，⌘O で既定の場所に移す．絞り込んだ選択は今回だけ使う．空白と移動済みを除き，利用者が開いたページは閉じるときに1回だけアーカイブする． |
| FR-007 | ポップアップは開いた元のページとの接続を保ち，48 ptのバーの下に要求された表示領域を確保する．プライベート窓ではマスクと読み取り専用のアドレスを出す．どちらも位置や大きさを保存せず，アーカイブしない．プライベート窓の Clear は取り消せない． |
| FR-008 | コピー後は Link copied を2秒表示する．Undo は変更のない行を分割の各タブも含めて元の順に未読み込みで戻し，以前の選択を復元する．Edit からも5秒以内に1回取り消せる．⌘Z はページに渡す． |

## プロセスとサービスの間の呼び出し

[main.swift](../../../macos/Sources/Ararat/main.swift) が窓と [EngineAdapter](../../../macos/Sources/AraratKit/EngineAdapter.swift) をつなぐ．実線の塗りつぶした矢印は同期呼び出し，開いた矢印は非同期の通知，破線は応答を表す．ここで明示的な期限があるのはページ移動の再試行である．上の時間は表示と取り消しの期限を決める．

### 検索とページの移動

```mermaid
sequenceDiagram
    participant Bar
    participant Chromium
    opt enabled regular search
        Bar-)Chromium: Request suggestions for generation
        Chromium--)Bar: Matching generation or no usable rows
    end
    Bar-)Chromium: Resolve search terms
    alt URL available
        Chromium--)Bar: Destination
        Bar-)Chromium: Navigate in target tab
    else unavailable
        Chromium--)Bar: No URL
        Bar->>Bar: Keep editable query
    end
```

### ページ内検索と復帰

```mermaid
sequenceDiagram
    participant Window
    participant Chromium
    Window-)Chromium: Find on focused page
    alt current reply
        Chromium--)Window: Count and active match
    else edited or closed
        Window->>Window: Cancel timer and ignore stale reply
    end
    Window-)Chromium: Retry affected tab
    alt offline or DNS
        Chromium--)Window: Host and error code
    else load or native error
        Chromium--)Window: Show browser content
    end
```

### 移動とポップアップの所属

```mermaid
sequenceDiagram
    participant Chromium
    participant Little
    participant Regular
    Chromium-)Little: Page popup with opener
    Little-)Regular: Select space and create provisional row
    alt valid destination and live page
        Regular--)Little: Row ID
        loop retry failed handoff every 100 ms until 10 s deadline
            Little->>Chromium: Move live tab
            Chromium-->>Little: Accepted or refused
        end
        alt accepted
            Little->>Little: Close or leave blank
        else expired or destination changed
            Little-)Regular: Discard provisional row
            Little->>Little: Restore previous item ID
        end
    else no row
        Little->>Little: Retain original page
    end
```

プロファイルを変えるには対応する通常窓が必要である．開き直すと元のページとの接続が切れる．起動時に Little Window は復元しない．

### クリップボードと読み上げ

```mermaid
sequenceDiagram
    participant Window
    participant AppKit
    alt URL available
        Window->>AppKit: Write URL to pasteboard
        Window->>AppKit: Post Link copied announcement
    else no URL
        Window->>Window: Skip copy
    end
    opt regular batch
        Window->>AppKit: Post visible message and Undo available
    end
```

Little Window はクリップボードへの書き込み結果を確認しない．読み上げ要求から実際に音声が出たかは分からない．

### 履歴と更新

```mermaid
sequenceDiagram
    participant Window
    participant Chromium
    participant Sparkle
    Window-)Chromium: Retry deletion for profile
    alt success
        Chromium--)Window: Clear warning across profile
    else failed
        Chromium--)Window: Keep warning until dismissal or resolution
    end
    alt update ready
        Sparkle-)Window: Offer restart in About or updater
    else no ready update
        Window->>Window: Omit restart action
    end
```
