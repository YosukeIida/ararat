# サイドバーの操作仕様

[画面一覧](../spec.ja.md)はFR-001〜008に対応する．SidebarHeaderView.swiftでは200pt未満でもMoreからReloadを，232pt未満でもToggle Sidebarを使える．ホストの幅が64ptを下回ると拡張機能をまとめて移す．分割時はフォーカスしたペインだけを操作する．

SidebarView.swiftは同一プロセスのonItemEditに編集を渡す．スナップショットが返らなければ表示を保つ．ドラッグ中を除き，ボタンを離すとフォルダを開閉する．Clearは保存項目を残し，Undoは変更済みの項目を飛ばす．最後のスペースの削除と，HTTP(S)のページがないときのサイトデータ消去は無効にする．

次の図は[EngineAdapter.swift](../../../macos/Sources/AraratKit/EngineAdapter.swift)を使うアプリの動作を示す．モックは外部と通信しない．どちらの操作にもサイドバー固有のタイムアウトはない．

```mermaid
sequenceDiagram
    participant UI as Sidebar
    participant Host as Tab host
    participant Page as Chromium page
    UI->>Host: Dispatch navigation on focused tab (sync)
    Host-)Page: Load or reload (async)
    alt Load completes
        Page--)UI: Update host and clear spinner via host
    else Stop or failure
        Page--)UI: End loading via host
    else Renderer exits
        Host--)UI: Show warning and allow reload
    end
```

```mermaid
sequenceDiagram
    participant UI as Media card
    participant Host as EngineAdapter
    participant Player as Chromium media session
    UI->>Host: performMediaAction (sync, live ID and generation)
    alt Closed, unavailable or rejected
        Host-->>UI: false
    else Accepted
        Host-)Player: Request playback change (async)
        Host-->>UI: true
        Player--)UI: Refresh on session change via host
    end
```
