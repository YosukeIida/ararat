# 窓の操作と表示の契約

[English](sidebar-state.md) · [記録と状態](../data-model.ja.md) · [Play](../mock/index.html#Default)

| 要件 | 操作と表示 |
|---|---|
| FR-001 | 幅を164〜500ptで変える．ページに240pt，右端に10pt残す．非表示時の窓幅は最小260ptである．200ptからReload，232ptからToggle Sidebarが現れる． |
| FR-002 | 選択中に⌘Sで隠す．キーウィンドウの高さの範囲で左端から−250〜5ptに150msとどまると，3辺の内側5ptに重なる．メニューの追跡中と押下中は保つ．窓の上，左の範囲外，パネルの右72ptを越えると隠す．左端から81pt未満までドラッグすると畳む．選択なしならパネルと割当済みのヒントを残す．全画面ではブラウザだけが左端で開く．終了時に元に戻す． |
| FR-003 | [SidebarDrag.swift](../../../macos/Sources/AraratUI/SidebarDrag.swift)は3ptでドラッグを始める．複製の上に挿入線を描く．一時展開したフォルダを離れると畳む．Escか拒否で行を動かさず複製を100msで戻す．別プロファイルのセルは不透明度35%にする． |
| FR-004 | ページへのドロップでは既存の分割方向を保つ．フォーカスに合わせて共通のホスト名，選択部分，2ptの枠を移す．間隔は10ptとする．ドラッグ中は枠，放したときに内容の寸法を変える．別窓に移っても配置を保つ．ページも画像もなければPage unavailableと表示する． |
| FR-005 | [SidebarView.swift](../../../macos/Sources/AraratUI/SidebarView.swift)は操作対象にメニューを付ける．移動できない項目は無効にする．フォルダ削除は確認する．メニューの追跡中と名前変更中はヒントを隠す． |
| FR-006 | ヘッダーとドックを固定し，一覧を指の半分の距離だけ動かす．最後の100msの方向，静止時は近い方で決める．[CreateSpaceView.swift](../../../macos/Sources/AraratUI/CreateSpaceView.swift)ではドックを隠し，空白だけの名前を受け付けない．送信中は両ボタンを無効にし，250ms後にCreating…を出す．失敗時は名前を残す． |
| FR-007 | [LibraryView.swift](../../../macos/Sources/AraratUI/LibraryView.swift)は幅113ptの左列を保つ．窓幅667pt未満で一覧を304ptから縮める．静止後に検索欄にフォーカスを移し，タイトルかURLで絞る．元の場所，元のToday，同じプロファイルで使える別のTodayの順で復元先を探す．廃止したプロファイルでは復元先を尋ねる．復元先がなければ項目を残し，成功時は一覧を閉じる．複数タブと一括削除は確認し，単独のタブは即時削除する． |
| FR-008 | [WorkspaceSession.swift](../../../macos/Sources/AraratKit/WorkspaceSession.swift)が30秒後かTry Againで再試行する．警告が現れたときにプロファイルごとに1回読み上げる．表示中に別の処理が失敗しても読み上げを繰り返さない．閉じた後，同じIDの再失敗では警告を出さない．新しいIDの依頼が失敗すると警告を再表示し，同じプロファイルの全窓を合わせて1回読み上げる．最後の処理が成功すると警告が消え，通知は出ない． |

[main.swift](../../../macos/Sources/Ararat/main.swift)が確認画面を出す．[WorkspaceAdapter.swift](../../../macos/Sources/AraratUI/WorkspaceAdapter.swift)は[Rustの処理](../../../core/ararat-ffi/src/lib.rs)をキューに入れる．図では同期呼び出しと非同期の応答を区別した．画面側にタイムアウトはない．250msは表示を変えるまでの時間である．モックはローカルの一括削除を描く．同期中は一覧で確認したIDだけを対象にする．

```mermaid
sequenceDiagram
    participant UI as Window
    participant Host as AppKit and engine
    UI-)Host: Request fullscreen
    alt Entry succeeds
        Host--)UI: Enter and show hold Esc
        Host--)UI: Exit and restore saved state
    else No entry
        UI->>UI: Keep original frame
    end
```

```mermaid
sequenceDiagram
    participant UI as Sidebar
    participant OS as AppKit
    participant Q as WorkspaceAdapter
    participant Core as WorkspaceStore
    opt Destructive action requiring confirmation
        UI-)OS: Present sheet
        OS--)UI: Cancel leaves state intact or confirm
    end
    opt Confirmed or direct edit
        UI-)Q: Queue create, move, split, restore or delete
        Q->>Core: Apply edit synchronously
        alt Accepted
            Core-->>Q: Snapshot
            Q--)UI: Refresh selection and rows
        else Rejected or write fails
            Core-->>Q: Error
            Q--)UI: Keep input or list and report failure
        end
    end
```

```mermaid
sequenceDiagram
    participant Q as WorkspaceSession
    participant E as Engine
    participant Store as WorkspaceStore
    participant W as Profile windows
    Q-)E: Purge item history at changedAt
    E--)Q: Completion
    opt Engine succeeds
        Q->>Store: Acknowledge request synchronously
        Store-->>Q: Success or error
    end
    alt Both succeed
        Q--)W: Remove resolved ID and update warning
    else Either fails
        Q--)W: Show undismissed failures
        Q-)Q: Retry after 30 s or on Try Again
    end
```
