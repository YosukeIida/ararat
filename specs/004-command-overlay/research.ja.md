# 重ねる画面に何を表示するか

[English](research.md) · [設計](plan.ja.md) · [決定](spec.ja.md) · [アーキテクチャ第7節](../../docs/architecture.ja.md) · [画面の比較記録](../../docs/mock-parity.ja.md)

2026年12月14日にオーナーが design の推奨を採用した．SQ-10 は12月13日に design が決めた．比較対象は `c3b9a7e5` である．

## 候補を選ぶ

- SQ-1，SQ-2，SQ-11．[CommandBarController](../../macos/Sources/AraratUI/CommandBarController.swift) は準備中の入力と最後の Return を覚えておく．一致しなければ Search だけを残し，Edit URL を空にすると最近のタブを戻す．Focus Search の案内は「Search…」，エラーは「Search engine unavailable.」とする．条件を満たせばパスワード保存や翻訳を2行目に置く．第7節の上限5行は端末内の候補に適用する．[表示位置を決める処理](../../macos/Sources/AraratUI/CommandBarPresenter.swift)は，欄が動かない範囲で検索エンジンの候補を最大3行追加する．操作を区別できるよう Switch to，Go to，Move Tab to を残す．Reopen Closed Tab は最後の1件を戻す．個別に選ぶときは Library を使う．
- SQ-8．[CommandBarView](../../macos/Sources/AraratUI/CommandBarView.swift) の枠は2 pt，U20 は1 ptである．Return の対象が分かるように，ポインターを重ねた行の濃さを8%にし，選択行にアクセント色を使う．パネルの角半径14 pt，行の角半径10 pt，余白10 ptは同心円にならないが，Swift の指定を保つ．
- SQ-3，SQ-5．プライベート窓の履歴の説明は記号を付けずに1文で示す．未選択時は Private Browsing を表示し，ドックに Library と + を残す．複数の窓で Today を共有できるので，窓を閉じると消えるという注記は省く．

## 復帰と通知

- SQ-6．第7節は接続失敗も挙げている．[エンジン](../../engine/ararat/ararat_tab.mm)が渡すのは ERR_INTERNET_DISCONNECTED，ERR_NAME_NOT_RESOLVED，ERR_NAME_RESOLUTION_FAILED に限る．拒否，切断，タイムアウト，証明書のエラーは Chromium が表示する．接続拒否を DNS の失敗と誤って伝えずに済む．
- SQ-9．[ページの枠](../../macos/Sources/AraratUI/SidebarContainerView.swift)の上端と右端から検索欄を8 pt離し，影とフォーカス枠の余白を取る．[FindBarView](../../macos/Sources/AraratUI/FindBarView.swift) は250 ms待って検索中の印を出す．9zzi では343 msと360 msで印を観測した．どちらも撮影後まで同じ検索が続いていたかは未確認である．
- SQ-4．[LittleWindowController](../../macos/Sources/Ararat/LittleWindowController.swift) は Copy Link に ToastPresentation.height を使う．36 ptは Little Window のほかの通知に使う．9zzo（`178f9d8f`）で macOS 27.2.1 と26.4の両方で高さ40 pt，記号14 pt，読み上げ要求を確認した．
- SQ-10．[WorkspaceAdapter](../../macos/Sources/AraratUI/WorkspaceAdapter.swift) はプライベート窓の行をアーカイブしない．[PrivateCrash](mock/index.html#PrivateCrash) では Close Tab を使う．[BatchProposal](mock/index.html#BatchProposal) は「Tabs archived. Undo available.」，Clear は「Tabs cleared. Undo available.」の読み上げを要求する．CurrentCrash と Batch は以前の例である．比較記録にあるのは単体テストの結果で，プライベート窓のクラッシュと Undo の実画面，VoiceOver の音声は未確認である．
- SQ-7．About と Sparkle のダイアログから再起動できる．ページには直前の操作の結果を出せるよう，U20 の Restart の常時表示は採用しない．
