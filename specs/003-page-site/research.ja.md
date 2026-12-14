# ページ操作の判断の根拠

[English](research.md) · [計画](plan.ja.md) · [決定](spec.ja.md) · [構成](../../docs/architecture.ja.md) · [照合記録](../../docs/mock-parity.ja.md)

2026-12-14にオーナーが7件の推奨案を承認した．`develop`（`b545ea99`）の実装と照合した．

| 決定 | 根拠と比較した案 |
|---|---|
| SQ-1 | [要求画面](../../engine/ararat/ararat_permission_prompt.cc)は要求をまとめる．一時許可に対応しない要求が1件でもあれば一時許可を隠す．通常のカメラ拒否は保存されるため，記憶するかを別に尋ねない． |
| SQ-2 | 赤い印はタブ内の拒否と保存済みのブロックを示す．件数は表示できる行数と一致しないことがある．ツールチップはSite controlsのままにし，開いて各行を確認する． |
| SQ-3 | [サイトの操作](../../macos/Sources/AraratUI/SiteControlsPopover.swift)は撮影ボタンを2つとも残す．接続情報がなければ灰色，接続エラーなら赤いNot Secureを示す．決定に従いDangerousは描かない．内部ページ，ファイル，読み込み失敗時の撮影可否はVMでの確認が残る． |
| SQ-4 | 固定した操作をパスワードと翻訳の前に置く．1個ならホストに72pt残る．2個なら44ptで下限の64ptを割るため，[全件を次の行に移す](../../macos/Sources/AraratUI/ExtensionActionViews.swift)．どの操作も隠れない． |
| SQ-5 | HTTPでもスライダーの記号を保つ．下端に黄橙色の警告を置けばホストの幅を保てる． |
| SQ-6 | 進捗の輪だけでは完了時に表示が消える．`0610d3b4`で[DownloadResults](../../macos/Sources/AraratKit/DownloadsModel.swift)が同じプロファイルの窓で未確認の結果を共有するようになった．9zzpの記録（`94d52d92`）では完了の印，一覧を開いたときの消去，再開できる中断の赤い印を確認した．実際のブロック時に出る赤い印は未確認である． |
| SQ-7 | `2a3dc69b`ではページに[固定した操作](../../macos/Sources/Ararat/main.swift)だけを表示していた．`feat/extension-grid`（`5d0e5fa8`）の一覧には固定を外した操作も載る．キーが未割当なら管理先にSite controlsを示し，割り当て済みならキーを案内する．macOS 26.4と27のVMで未固定の操作の実行，ポップアップの表示，固定，キー未割当時の通知の文面を確認した．割り当て済みの通知はVMでは未確認である． |

`2a3dc69b`の[SidebarDrag.swift](../../macos/Sources/AraratUI/SidebarDrag.swift)は幅と件数で列数を決めていた．`5d0e5fa8`の製品とモックはサイドバーのSQ-3に従い，228pt未満で2列，228pt以上で4列にする．一覧のアイコンとシステム色は表示例である．
