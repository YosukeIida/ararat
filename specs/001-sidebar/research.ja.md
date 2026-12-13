# サイドバーの寸法と操作の根拠

[仕様の決定記録](spec.ja.md)で画面の未決事項はすべて解決した．[寸法の記録](../../docs/research/arc-sidebar-layout.ja.md)，[照合表](../../docs/mock-parity.ja.md)，`macos/Sources/AraratUI`のSwiftファイルを照合した．

| 決定 | 根拠と比較対象 | 描画 |
|---|---|---|
| SQ-1，SQ-2 | SidebarStateの初期幅は173ptである．SidebarHeaderViewのボタンは角の丸みがないパネルの左端から80pt離れている．角半径は4ptを保つ．U20は6ptである． | [ヘッダー](mock/index.html#Header) |
| SQ-3 | 47ptのタイル4枚と8ptの間隔5か所には228ptを要する．承認済みのモックは幅228pt未満で2列，以上で4列とし，空き枠の幅も保つと仮定した．現行アプリの `SidebarDragMetrics.favoriteColumns` は列数をお気に入りの件数までに制限する．幅173pt以上228pt未満では3件以上で3列になる．1件なら内幅いっぱいに広がり，幅240ptでも3件なら3列になる． | [3件](mock/index.html#Three) |
| SQ-4，SQ-5，SQ-6，SQ-7，SQ-16 | 空の一覧では8pt空ける．ホストで現在のページが分かるためタイルの塗りは常に8%とする．画像がなければタイルには頭文字，行には地球を使う．選択行は1件とする．閉じてもお気に入りは残り，削除で消える． | [タイル](mock/index.html#Tiles) |
| SQ-9，SQ-10，SQ-11，SQ-12，SQ-13，SQ-14 | ＋と独立に⌘Tを使い，Clearにはキーを割り当てない．混雑時も両端の32ptボタンの間に高さ24ptの塗りと選択中の記号を残す．メディアはその上に置く．開閉ボタンはU20の対応表の14ptからSidebarStateの16ptに合わせる． | [ドック](mock/index.html#Dense) |
| SQ-15 | SidebarViewはボタンを離すと更新する．ドラッグ時だけ600ms待ち，開くとき220ms，閉じるとき140msかける．視差効果を減らす設定では動きを省く．モックは前後を描く．U20は開閉とも約120msである． | [フォルダ](mock/index.html#Folder) |
