# 機能仕様　ページとサイトの操作

**ブランチ**　`docs/page-site-flow`

**作成日**　2026-12-13

**状態**　2026-12-14に画面の仕様を決定した．基点`89872b77`ではSQ-6とSQ-7は未実装だった．

**対象**　U20のCの原画7枚と確認表を，現在のブラウザの操作と照合する．

## 利用場面と受け入れ条件

### 利用場面1　ページを見分けて拡張機能を使う（優先度 P1）

アドレスのコピーや拡張機能の実行の前に，開いているページを確認したい．拡張機能を3個固定し，翻訳とパスワードの提案がない窓で試す．

1. 長いホスト名のタブを選び，サイドバーを240 ptから199 ptに狭める．末尾が残り，3個とも欄の下に移る．1個の固定を解除すると2個が残る．幅を戻すと2個とも欄に入る．
2. リンクをコピーすると，アドレスの横にチェックが付き，ページにLink copiedが2秒間出る．アドレスをクリックするとコマンドバーでURL全体を編集できる．
3. 拡張機能のポップアップを閉じ，メニューから削除を選んで取り消す．固定とタブが残る．Peekで実行すると，先にタブで開くよう案内が出る．
4. ショートカットを割り当てずにWeb StoreからFernを追加する．元の窓のダイアログでSite controlsへの案内を確認して閉じる．サイト操作を開き，固定せずにFernを実行する．グリッドで固定してから解除すると，欄か下段から消え，グリッドには残る．非公開窓ではそこで許可した拡張機能だけが並ぶ．キーを割り当てて追加した場合は従来のショートカット案内だけが出る．

### 利用場面2　要求元を確かめて回答する（優先度 P1）

どのページに権限を与えるか，どの範囲を撮影するかを確認したい．タブを2枚開き，分割した右側にも同じサイトを表示して試す．

1. 確認中に同じタブがカメラを要求する．別のタブに移って戻る．確認に回答すると権限シートが現れる．Escで閉じると回答は残らない．要求が待機中のペインを選ぶと，そのペインだけが暗くなる．未保存のタブを閉じると，Cancelでタブが残り，Leaveで消える．
2. 通知だけを拒否してNotificationsの行を確認する．次にカメラを先に拒否し，通知を許可した場合と拒否した場合の両方で2行を確認する．カメラを拒否し，赤い点から権限メニューを開く．値を変えてからリセットする．既定値と変更できない行も確認する．証明書を開き，シートを閉じてページに戻る．
3. 範囲をドラッグして放すと画像がコピーされる．次の選択はEscで中止する．ページ全体を撮影し，大きすぎるページでも試す．成功したときだけクリップボードの画像が変わる．

### 利用場面3　ダウンロードを終えてファイルを探す（優先度 P1）

転送を再開し，ファイルを残して履歴を消したい．過去の履歴がある通常のプロファイルと非公開窓で試す．

1. 転送を始め，Libraryにポインタを0.2秒置く．一時停止して再開し，完了を待つ．リングが止まり，再び進む．一覧を開いたまま転送が完了するとリングが消える．次の転送を中止する．中断した項目は再開ボタンがある場合に再開する．
2. 全履歴を開き，配布元で絞って表示分を消去する．絞り込みを解除するとほかの履歴が残っている．全消去しても転送中と一時停止中の項目が残る．保存したファイルをFinderで開ける．
3. 非公開窓で履歴を消去しても通常の履歴は変わらない．非公開窓で一覧が空ならLibraryを押しても何も開かない．通常の窓で今回の項目がないときにLibraryをクリックすると，直接Libraryが開く．
4. 同じプロファイルの通常窓を2枚，別のプロファイルの窓を1枚，同じ非公開プロファイル（OTR）の窓を2枚開く．一覧を閉じたまま完了，再開できる中断，失敗，ブロックを順に試す．その都度，対象の通常窓2枚に印が出ることを確認する．どちらかの窓でホバーかクリックで一覧を開くか，LibraryのDownloadsを開く．両方の印が消え，一覧を閉じても消えたままになる．非公開窓でも繰り返す．ほかのプロファイルで未確認の結果を残し，その印が消えないことを確かめる．転送を中止したときも，再起動して履歴を復元したときも印は出ない．

### 境界条件

アドレス未確定のタブではCopy Linkを無効にする．タブ未選択時は両ボタンを隠す．接続に失敗してもホスト名が残る．ブラウザ全体の既定値だけでは赤い点は付かない．幅か高さが2 pt未満の選択は通知せずに中止する．消失したファイルはドラッグできない．総量が不明なら割合を示さない．

## Screens（画面）

| 画面 | 利用場面 | 表示状態 | Mock |
|---|---|---|---|
| アドレス | 1 | Host · 240 pt | [mock](mock/index.html#Host) |
| アドレス | 1 | Dark Host | [mock](mock/index.html#DarkHost) |
| アドレス | 1 | Focus | [mock](mock/index.html#Focus) |
| アドレス | 1 | Dark Focus | [mock](mock/index.html#DarkFocus) |
| アドレス | 1 | Copy Hover | [mock](mock/index.html#CopyHover) |
| アドレス | 1 | Dark Copy Hover | [mock](mock/index.html#DarkCopyHover) |
| アドレス | 1 | Copy Focus | [mock](mock/index.html#CopyFocus) |
| アドレス | 1 | Dark Copy Focus | [mock](mock/index.html#DarkCopyFocus) |
| アドレス | 1 | Site Hover | [mock](mock/index.html#SiteHover) |
| アドレス | 1 | Dark Site Hover | [mock](mock/index.html#DarkSiteHover) |
| アドレス | 1 | Site Focus | [mock](mock/index.html#SiteFocus) |
| アドレス | 1 | Dark Site Focus | [mock](mock/index.html#DarkSiteFocus) |
| ページ | 1 | No Tab | [mock](mock/index.html#NoTab) |
| ページ | 1 | Pending | [mock](mock/index.html#Pending) |
| ページ | 1 | Blank | [mock](mock/index.html#Blank) |
| ページ | 1 | New Tab | [mock](mock/index.html#NewTab) |
| ページ | 1 | Long | [mock](mock/index.html#Long) |
| ページ | 1 | Long host · 164 pt | [mock](mock/index.html#Narrow) |
| ページ | 1 | IPv6 | [mock](mock/index.html#IPv6) |
| ページ | 1 | Private | [mock](mock/index.html#Private) |
| ページ | 1 | Internal | [mock](mock/index.html#Internal) |
| ページ | 1 | Long Internal | [mock](mock/index.html#LongInternal) |
| ページ | 1 | File | [mock](mock/index.html#File) |
| ページ | 1 | Long File | [mock](mock/index.html#LongFile) |
| ページ | 1 | Data | [mock](mock/index.html#Data) |
| ページ | 1 | Offline | [mock](mock/index.html#Offline) |
| ページ | 1 | Private Internal | [mock](mock/index.html#PrivateInternal) |
| 提案 | 1 | One pin · 72 pt for host | [mock](mock/index.html#Offers) |
| 提案 | 1 | Two pins · overflow | [mock](mock/index.html#TwoOffers) |
| 提案 | 1 | Password | [mock](mock/index.html#Password) |
| 提案 | 1 | Translation | [mock](mock/index.html#Translation) |
| 提案 | 1 | Translate Failure | [mock](mock/index.html#TranslateFailure) |
| 固定 | 1 | One | [mock](mock/index.html#One) |
| 固定 | 1 | Two pins · drag to 199 pt | [mock](mock/index.html#Two) |
| 固定 | 1 | Three pins · drag to 199 pt | [mock](mock/index.html#Three) |
| 固定 | 1 | Three tiles · unpin Fern | [mock](mock/index.html#OverflowThree) |
| 固定 | 1 | Overflow One | [mock](mock/index.html#OverflowOne) |
| 固定 | 1 | Five pins · 173 pt | [mock](mock/index.html#Wrapped) |
| 固定 | 1 | Pin Focus | [mock](mock/index.html#PinFocus) |
| 固定 | 1 | Disabled | [mock](mock/index.html#Disabled) |
| 固定 | 1 | Long Badge | [mock](mock/index.html#LongBadge) |
| 固定 | 1 | Peek | [mock](mock/index.html#Peek) |
| 拡張機能 | 1 | Context | [mock](mock/index.html#Context) |
| 拡張機能 | 1 | Tile Context | [mock](mock/index.html#TileContext) |
| 拡張機能 | 1 | Managed | [mock](mock/index.html#Managed) |
| 拡張機能 | 1 | Store | [mock](mock/index.html#Store) |
| 拡張機能 | 1 | Shortcut Notice | [mock](mock/index.html#ShortcutNotice) |
| 拡張機能 | 1 | Grid | [mock](mock/index.html#Grid) |
| 拡張機能 | 1 | Right-click Fern to pin | [mock](mock/index.html#PinGrid) |
| ダイアログ | 2 | Confirm | [mock](mock/index.html#Confirm) |
| ダイアログ | 2 | Camera and microphone | [mock](mock/index.html#Together) |
| ダイアログ | 2 | Location | [mock](mock/index.html#Location) |
| ダイアログ | 2 | Notifications · two buttons | [mock](mock/index.html#Notifications) |
| ダイアログ | 2 | Long Origin | [mock](mock/index.html#LongOrigin) |
| ダイアログ | 2 | Waiting | [mock](mock/index.html#Waiting) |
| ダイアログ | 2 | Narrow Prompt | [mock](mock/index.html#NarrowPrompt) |
| ダイアログ | 2 | Auth | [mock](mock/index.html#Auth) |
| ダイアログ | 2 | Close a tab with unsaved changes | [mock](mock/index.html#Unsaved) |
| ダイアログ | 2 | MIDI · two buttons | [mock](mock/index.html#Midi) |
| ダイアログ | 2 | First request | [mock](mock/index.html#AnotherRequest) |
| 権限 | 2 | Managed Page | [mock](mock/index.html#ManagedPage) |
| 権限 | 2 | Refused Page | [mock](mock/index.html#RefusedPage) |
| 権限 | 2 | Picture Start | [mock](mock/index.html#PictureStart) |
| 接続 | 2 | HTTP · no warning glyph | [mock](mock/index.html#Http) |
| 接続 | 2 | Bad | [mock](mock/index.html#Bad) |
| 撮影 | 2 | Capture | [mock](mock/index.html#Capture) |
| 撮影 | 2 | Full Capture | [mock](mock/index.html#FullCapture) |
| 撮影 | 2 | Large | [mock](mock/index.html#Large) |
| 撮影 | 2 | Capture Failure | [mock](mock/index.html#CaptureFailure) |
| 撮影 | 2 | Tool Hover | [mock](mock/index.html#ToolHover) |
| 撮影 | 2 | Tool Focus | [mock](mock/index.html#ToolFocus) |
| 転送 | 3 | Two transfers · 34 of 100 MB | [mock](mock/index.html#Weighted) |
| 転送 | 3 | Start | [mock](mock/index.html#Start) |
| 転送 | 3 | Ask | [mock](mock/index.html#Ask) |
| 転送 | 3 | Reduce Motion · skip flight | [mock](mock/index.html#Quiet) |
| 転送 | 3 | Start without total | [mock](mock/index.html#Unknown) |
| 転送 | 3 | Interrupted · unseen | [mock](mock/index.html#InterruptedDock) |
| 転送 | 3 | Failed · unseen | [mock](mock/index.html#FailedDock) |
| 転送 | 3 | Complete · unseen | [mock](mock/index.html#Finished) |
| 転送 | 3 | Missing | [mock](mock/index.html#Missing) |
| 転送 | 3 | Blocked · unseen | [mock](mock/index.html#BlockedDock) |
| 転送 | 3 | Private · unseen | [mock](mock/index.html#PrivateDock) |
| 転送 | 3 | Private Run Dock | [mock](mock/index.html#PrivateRunDock) |
| 転送 | 3 | Paused · retained ring | [mock](mock/index.html#PausedDock) |
| 履歴 | 3 | History | [mock](mock/index.html#History) |
| 履歴 | 3 | Window · 600 pt | [mock](mock/index.html#Small) |
| 履歴 | 3 | Only earlier sessions | [mock](mock/index.html#Previous) |

## Screen decisions（画面の決定）

2026-12-14にオーナーがdesignの推奨案を採用した．SQ-1〜SQ-5は現行どおりとする．Stage 1ではSQ-6とSQ-7の変更を描いた．以下の現行動作は基点`89872b77`での動作を指す．

| ID | 画面 | 決定 | 要件 |
|---|---|---|---|
| SQ-1 | [Answer a page › Camera · temporary grant available](mock/index.html#Camera)<br>[Answer a page › Camera and microphone](mock/index.html#Together)<br>[Answer a page › Notifications · two buttons](mock/index.html#Notifications)<br>[Answer a page › First request](mock/index.html#AnotherRequest) | 通常窓の拒否はサイトに保存する．要求元と要求内容，BlockとAllowを示す．全件で一時許可が可能ならAllow this timeを加える．チェック欄，機器選択，アイコン，補足，件数は省く． | FR-003 |
| SQ-2 | [Answer a page › Blocked · Site controls](mock/index.html#Tooltip)<br>[Change site permissions › Blocked Panel](mock/index.html#BlockedPanel)<br>[Check site decisions › Notifications Blocked Panel](mock/index.html#NotificationsBlockedPanel)<br>[Check site decisions › Both Blocked Panel](mock/index.html#BothBlockedPanel)<br>[Check site decisions › Camera Denied Panel](mock/index.html#CameraDeniedPanel) | Site controlsのままにする．赤い点で拒否を示し，ポップオーバーで権限の行を確認する． | FR-004 |
| SQ-3 | [Inspect the connection › Internal page · capture tiles](mock/index.html#InternalPanel)<br>[Inspect the connection › File Panel](mock/index.html#FilePanel)<br>[Inspect the connection › Offline Panel](mock/index.html#OfflinePanel)<br>[Inspect the connection › Not Secure · red](mock/index.html#ErrorPanel) | 内部ページ，ファイル，読み込み失敗時も撮影ボタンを2個置く．各ページで撮影できるかは製品のVMで確認する．接続情報がなければ灰色のNo connection information，接続エラーなら赤のNot Secureを示す．ungoogledのパッチでSafe Browsingを除いているため，Dangerousは出ない． | FR-004，FR-005 |
| SQ-4 | [Use page offers › One pin · 72 pt for host](mock/index.html#Offers)<br>[Use page offers › Two pins · overflow](mock/index.html#TwoOffers) | 左から固定した操作，パスワード，翻訳，Copy Link，サイト操作の順に置く．固定が1個なら72 pt残る．2個なら44 ptになるため両方を下に移す． | FR-002 |
| SQ-5 | [Inspect the connection › HTTP · no warning glyph](mock/index.html#Http)<br>[Inspect the connection › Warning](mock/index.html#Warning) | 欄内の表示を保ち，フッターに黄の警告を出す． | FR-001 |
| SQ-6 | [Track a transfer › Complete · unseen](mock/index.html#Finished)<br>[Track a transfer › Interrupted · unseen](mock/index.html#InterruptedDock)<br>[Track a transfer › Failed · unseen](mock/index.html#FailedDock)<br>[Track a transfer › Blocked · unseen](mock/index.html#BlockedDock) | 現行は実行中と一時停止中にリングを出す．未確認の完了，中断（再開可能な場合を含む），失敗，ブロックをLibraryの印で示し，一覧を開いたプロファイルの全窓で消す． | FR-006 |
| SQ-7 | [Read the address › Secure · one permission](mock/index.html#Secure)<br>[Use pinned actions › Two overflow tiles · 199 pt](mock/index.html#OverflowTwo)<br>[Manage extensions › Install Notice](mock/index.html#InstallNotice)<br>[Manage extensions › Shortcut Notice](mock/index.html#ShortcutNotice) | 現行ではページから実行できるのは固定した操作だけで，Web Storeの管理方法の案内はWindowメニューのExtensionsを案内する．サイト操作に全拡張機能のグリッドを戻し，管理方法を示す場合（`show_how_to_manage()`が真）だけ案内先をサイト操作に変更する．キー割り当て済みなら従来のショートカット案内を保つ． | FR-002 |

## 要件

### 機能要件

- **FR-001** 選択中のホスト名からポートを除き，IPv6の角括弧を残す．長いホスト名は表示域の先頭16 ptをぼかす．ファイル名と内部URLは先頭を残す．埋め込みデータはdata:だけを示す．クリックでEdit URLを開く．24 ptのボタン2個の間隔と右端の余白は4 ptとする．ページにフォーカスを残して現在のアドレスをコピーする．HTTPではスライダーを保ち，フッターに黄の警告を出す．
- **FR-002** 固定はプロファイルごと，バッジは選択中のタブごとに表示する．欄内に固定した操作を置くときはホスト名に64 ptを確保する．足りなければ全件をお気に入りと同じ列の高さ32 ptの行に移す．ポリシーに応じてUnpin，Manage Extension，Remove…を選べる．固定操作とCopy Linkの間にパスワード，翻訳の順で提案を置く．サイト操作には未固定のものを含め，このプロファイルの全拡張機能の操作を並べる．許可された操作を実行でき，固定と解除も権限に従う．Web Storeから追加したときは，`show_how_to_manage()`が真の場合に「Find it in Site controls.」と表示する．キー割り当て済みなら従来のショートカット案内を出す．
- **FR-003** タブごとに1件ずつペインの上端中央に出す．権限シートの幅は340 ptとペイン幅の小さい方とする．そのペインだけをライトで6%，ダークで25%暗くする．サイドバーは操作できる．権限にはReturnの既定の回答を設けない．通常窓のカメラの例ではBlockをサイトに保存する．全件が一時許可に対応するときだけAllow this timeを出す．
- **FR-004** このタブでの拒否とサイト固有の拒否に印を付ける．権限と選べる値を示し，個別に指定した値だけリセットできる．変更に失敗したら元の値を保つ．証明書はチェーンがある場合だけ開ける．All Site Settings…はWebsitesの該当サイトを開き，例外がなければ一覧を開く．拒否時もツールチップはSite controlsとする．
- **FR-005** 幅262 ptのポップオーバーに範囲撮影とページ全体の撮影を置く．選択は操作中のペインに限る．成功，サイズ超過，その他の失敗を通知1件で示す．
- **FR-006** リングは現在のプロファイルのバイト数で進捗を重み付けする．動きを減らす設定では1.10秒の飛行を省く．今回の項目か再開可能な中断があれば，クリックかホバーで幅240 ptの一覧を開く．高さ48 ptの行を新しい順に並べる．同じプロファイルの全窓でLibraryに印を出す．未確認の完了には青緑の点を出し，転送中の項目がなければ一周したリングも出す．未確認の失敗とブロックを完了より優先し，赤い点を出す．中断（状態3）は再開できても失敗に含める．一時停止では進捗リングを残す．一時停止と中止では点を付けない．非公開窓は同じOTRの全窓で印を共有し，通常窓とは分ける．どの窓でどちらの一覧を開いても，そのプロファイルの全窓で印を消す．既読は起動中だけ記録し，復元した履歴には印を出さない．
- **FR-007** 実行可能な操作を常に示す．転送中はサイズと進捗バーを出し，残り時間が分かれば添える．完了後のポップオーバーにはサイズとホスト名を示す．保存済みのファイルはドラッグできる．KeepとDiscardは提示された場合に限る．
- **FR-008** プロファイルの全履歴を名前か配布元URLで検索する．行の間隔は56 ptとし，操作がある行の幅が264 pt未満ならファイル名を別の行に出す．対象内で消去可能な履歴だけを消す．非公開窓ではOpen in Libraryの位置にClear Allを置く．

### 主な対象

タブは現在のアドレスと待機中のダイアログを持つ．サイトの権限はオリジンとプロファイルに属する．ダウンロード履歴はファイルの有無にかかわらず残る．

## 成功条件

### 確認方法

- **SC-001** 利用場面1の両方の幅で3個すべてを操作できる．どのホストでも完全なアドレスをコピーできる．固定前と解除後のどちらもグリッドからFernを実行できる．
- **SC-002** 利用場面2で同じタブの要求が重ならず，ほかのペインは暗くならない．中止と失敗ではクリップボードが変わらない．
- **SC-003** 窓幅600 ptと667 ptでClear Shownを実行し，該当する消去可能な行がすべて消える．ほかの履歴と保存したファイルは1件も消えない．一覧を開いたプロファイルの印だけがすべて消える．復元した項目には印が1件も付かない．

## 前提

[§7の決定](../../docs/architecture.md#7-macos-ui)と[確認表](../../docs/mock-parity.md#review-ledger)を基準にした．基点`89872b77`ではURL欄のメニュー，グリッド，Libraryの印は未実装だった．縦長の撮影と翻訳タイルは保留中で，広告ブロッカーは内蔵しない．作例は青緑のLookを使う．お気に入りは228 pt未満で2列，以上で4列とし，塗りを8%とした．時間経過，ホバー，入力，ドラッグはクリックで進める．モックでは権限シートの本文をクリックしてもEscと同じ動作になる．システムのシートとCの外の遷移先は例示である．

### U20からの変更点と例示の範囲

URL欄は幅240 ptのサイドバーで224 × 36 ptとする．Copy Linkの通知中もホスト名を残す．ボタンのフォーカス枠はフルキーボードアクセスを有効にした例である．三つの固定操作の例では，サイドバーの右端をクリックすると幅が変わる．199 ptで先頭のタイルを右クリックし，Unpinを選んでから幅を戻せる．

権限シートを閉じるにはEscを押す．HTTPの作例は要求元のスキームとポートを含む．HTTPSではスキームを省く．確認中に届いた要求は先のダイアログが閉じるまで待つ．同じタブで移動を始めるとページの確認が消え，移動が完了すると保留中の権限要求が消える．未保存の変更を破棄する確認は窓全体を操作できなくする．HTTP認証を取り消した例では同じタブに401の本文を示す．

サイト操作のPermissions forの行には，サイトから取得できた権限を並べる．HTTPSでは自動ピクチャ・イン・ピクチャの既定値も示す．翻訳は対象ページのURL欄から開く．内部ページのExtensionsにはグリッドの代わりに「Extensions cannot run on Ararat pages.」と表示する．Developer Modeは置かない．証明書はシートを開く前にポップオーバーを閉じる．

ダウンロードの一覧は過去に再開できる状態で中断した項目からも開く．過去の完了分だけならLibraryを直接開く．完了した行にFinderでの表示，開く操作，履歴からの削除を置く．転送中の危険なファイルは消去対象から外す．通常窓を閉じても転送は続く．最後の非公開窓を閉じるときのシステムの確認は描いていない．
