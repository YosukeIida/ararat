# 機能仕様　コマンドバーと重ねる画面

**ブランチ**　`docs/command-overlay-flow`

**作成日**　2026-12-13

**状態**　草案

**対象**　U20のDの12枚とCommandBarの全体図を現行のブラウザと比較する．

## 利用場面と受け入れ試験

### 利用場面1　移動先を選ぶ（P1）

読んでいるページを残したまま，目的のページを探したりコマンドを実行したりしたい．選択を誤ると元のページが置き換わる．

**単独での確認**　Todayの2件とピン1件を開く．別のページを訪れて閉じる．検索候補の例では検索サービスの候補を有効にする．

1. New Tabでreefと入力する．Reef surveyにポインタを置き，Returnで検索が開くことを確認する．同じ行をクリックするとタブが切り替わる．↓で選んで履歴の到着を待つと，アドレスと選択がReef surveyのまま残る．

2. 履歴を開く．⌘Lでアドレスを編集してReturnと⌘Returnを比べる．欄を空にしてReturnで最近の先頭のタブへ移る．候補の準備中に確定しても移動は1回である．検索できなければ再試行する．

3. setと入力してSettings…を選ぶ．フォルダを開く操作とタブの移動を別々に試す．Controlを押したまま候補を往復する．一度取り消し，次にControlを離して切り替える．短押しでも試す．

### 利用場面2　ページ内を探し，失敗から復帰する（P1）

今の一致箇所を確認し，読み込みに失敗しても同じページに戻りたい．別のタブを再読み込みすると作業が中断する．

**単独での確認**　tideが3件，lanternが1件，basaltが0件のページを使う．初回の検索が遅い場合も試す．オフライン，DNS，接続拒否，クラッシュの例を用意する．

1. ページ内検索でtideを入力して待つ．3か所の順序と前後への移動，1件，0件を確認する．検索中に閉じるとスピナーは再表示されない．

2. オフラインとDNSの失敗を，接続の回復前後に再試行する．証明書の詳細を開く．クラッシュした各ページを再読み込みする．もう一方のボタンでも試し，Today，ピン，プライベートタブを比べる．

### 利用場面3　操作する窓を区別する（P1）

ページの状態を保って移動し，プライベートな作業を分け，一括操作を元の窓で取り消したい．窓を取り違えると閲覧先が残ったり別のタブが戻ったりする．

**単独での確認**　2つのスペース，2つのプロファイル，通常窓，プライベート窓を使う．発表用ページ，履歴の削除失敗，更新の準備ができた状態を用意する．

1. 通常窓とLittle Windowでリンクをコピーし，アイコン，高さ，読み上げを比べる．Little Windowの各メニューと編集を取り消す．プロファイルを変え，スペースを絞ってページを移す．移動を拒否した場合は元の窓を確認する．親を閉じてから発表用の窓をもう1つ開く．私用のポップアップでも親を閉じて比べる．

2. プライベートタブ3件が未選択の窓と新規の窓を比べる．私用窓で検索する．最後のタブを閉じ，Clearでも試す．開き直して通常の履歴とアーカイブを確認する．

3. ピンを表示してTodayを消去する．リンクをコピーし，5秒以内にEditから取り消す．Archive Tabs Belowと期限後も試す．読み上げと表示を比べる．履歴の削除を再試行し，再度失敗したら通知を閉じる．AboutでRestart to Updateを確認する．

### 境界条件

操作中のタブを特定できなければFocus SearchのReturnでは移動しない．編集前や閉じた後の結果は無視する．選んだ候補が消えたら入力と先頭の選択を戻す．操作対象のタブが変わった場合は別のタブを操作しない．切替候補がなければ元のページを保つ．移動を拒否しても元のページを失わない．最後の私用窓でダウンロード中なら先に確認が出る場合がある．

## Screens（画面）

| 画面 | 利用場面 | 表示状態 | Mock |
|---|---|---|---|
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | 閲覧中 | [mock](mock/index.html#Home) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | 暗い外観で閲覧中 | [mock](mock/index.html#DarkHome) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | タブが1件 | [mock](mock/index.html#Solo) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | Reefにポインタを置く | [mock](mock/index.html#Hover) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | 候補の準備中 | [mock](mock/index.html#Preparing) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | 検索専用 | [mock](mock/index.html#SearchOnly) |
| CommandBar / D-CommandBar / D-CommandBarPanels | 1 | 検索サービスの候補 | [mock](mock/index.html#Suggested) |
| D-CommandBarRows | 1 | 2行目のコマンド | [mock](mock/index.html#SettingsQuery) |
| D-CommandBarRows | 1 | スペースとフォルダへの移動 | [mock](mock/index.html#Travel) |
| D-CommandBarRows | 1 | ページの翻訳 | [mock](mock/index.html#Translate) |
| D-CommandBarRows | 1 | パスワードの保存 | [mock](mock/index.html#Offer) |
| D-CommandBarRows | 1 | 閉じたタブを開く | [mock](mock/index.html#Restore) |
| D-FindBar / D-FindBarPage | 2 | 記事の本文 | [mock](mock/index.html#Read) |
| D-FindBar / D-FindBarPage | 2 | 前の一致にポインタを置く | [mock](mock/index.html#Previous) |
| D-FindBar / D-FindBarPage | 2 | 閉じるボタンにフォーカス | [mock](mock/index.html#Focus) |
| D-ErrorPages | 2 | オフライン | [mock](mock/index.html#Offline) |
| D-ErrorPages | 2 | 名前を解決できない | [mock](mock/index.html#DNS) |
| D-SadTab | 2 | Todayのクラッシュ | [mock](mock/index.html#Crash) |
| D-SadTab | 2 | ピンのクラッシュ | [mock](mock/index.html#PinCrash) |
| D-ErrorPages | 2 | 証明書の警告 | [mock](mock/index.html#Certificate) |
| D-ErrorPages | 2 | 接続拒否 | [mock](mock/index.html#Refused) |
| D-LittleWindow | 3 | Little Window | [mock](mock/index.html#Little) |
| D-LittleWindow | 3 | Openにポインタを置く | [mock](mock/index.html#OpenHover) |
| D-LittleWindow | 3 | Openにフォーカス | [mock](mock/index.html#OpenFocus) |
| D-LittleWindow | 3 | メニューボタンにポインタを置く | [mock](mock/index.html#Chevron) |
| D-LittleWindow | 3 | アドレスなし | [mock](mock/index.html#Blank) |
| D-LittleWindow | 3 | 移動先を利用できない | [mock](mock/index.html#Refusal) |
| D-LittleWindow | 3 | 移動後も窓を残す | [mock](mock/index.html#Keep) |
| D-LittleWindow / D-PrivateWindow | 3 | 発表用の窓を開く | [mock](mock/index.html#Presenter) |
| D-LittleWindow / D-PrivateWindow | 3 | 私用窓から発表する | [mock](mock/index.html#PrivatePresenter) |
| D-PrivateWindow | 3 | 新しい私用窓 | [mock](mock/index.html#PrivateStart) |
| D-PrivateWindowEmpty | 3 | 3行とも未選択 | [mock](mock/index.html#NoSelection) |
| D-PrivateWindow | 3 | 私用タブのクラッシュ（修正前） | [mock](mock/index.html#CurrentCrash) |
| D-PrivateWindow | 3 | 私用タブのクラッシュ（決定） | [mock](mock/index.html#PrivateCrash) |
| D-TabSwitcher | 1 | Controlの長押し | [mock](mock/index.html#Hold) |
| D-TabSwitcher | 1 | 短押し | [mock](mock/index.html#Quick) |
| D-Toasts | 3 | Todayの消去 | [mock](mock/index.html#Before) |
| D-Toasts | 3 | Undoにポインタを置く | [mock](mock/index.html#UndoHover) |
| D-Toasts | 3 | Undoにフォーカス | [mock](mock/index.html#UndoFocus) |
| D-Toasts | 3 | 下のタブをアーカイブ | [mock](mock/index.html#Below) |
| D-Toasts | 3 | アーカイブ通知の読み上げ（修正前） | [mock](mock/index.html#Batch) |
| D-Toasts | 3 | アーカイブ通知の読み上げ（決定） | [mock](mock/index.html#BatchProposal) |
| D-Toasts | 3 | リンクのコピー | [mock](mock/index.html#Copy) |
| D-Toasts | 3 | 一部の履歴が残った状態 | [mock](mock/index.html#Failure) |
| D-Toasts | 3 | 再試行の失敗 | [mock](mock/index.html#FailedAgain) |
| D-Toasts | 3 | 再起動して更新 | [mock](mock/index.html#Ready) |

## 画面の決定

### 2026-12-14のオーナーの決定（designの推奨）

| ID | 画面 | 決定 | 要件 |
|---|---|---|---|
| SQ-1 | [Open a page › Only the typed row](mock/index.html#Miss)<br>[Open a page › Cleared address](mock/index.html#ClearedEdit)<br>[Open a page › Waiting for index](mock/index.html#Preparing)<br>[Open a page › Return queued](mock/index.html#Queued) | 該当なしではSearchだけを残す．Edit URLを消した後は最近のタブを出し，Returnで先頭へ移る．準備中は線を出さず入力を保留する． | FR-001 |
| SQ-2 | [Open a page › Search only](mock/index.html#SearchOnly)<br>[Open a page › Search engine unavailable](mock/index.html#Unavailable)<br>[Run a command › Save password](mock/index.html#Offer)<br>[Run a command › Translate page](mock/index.html#Translate)<br>[Open a page › Provider suggestions](mock/index.html#Suggested) | Search…と検索失敗時の「Search engine unavailable.」を残す．先頭行があればパスワードや翻訳の操作を2行目に置く．§7の上限5件はローカルの候補に適用し，検索サービスの候補を最大3件追加する． | FR-002 |
| SQ-3 | [Browse privately › Private results](mock/index.html#PrivateQuery) | アイコンを付けず「Nothing is added to history in a private window.」だけを表示する． | FR-007 |
| SQ-4 | [Undo a batch › Link copied](mock/index.html#Copied)<br>[Open in a space › Link copied](mock/index.html#LittleCopy) | Little Windowでも通常窓と同じ高さ40ptの通知に14ptのリンクアイコンとLink copiedを表示し，VoiceOverに読み上げを要求する．実装済みで，実際の音声は未確認である． | FR-008 |
| SQ-5 | [Browse privately › Three unselected tabs](mock/index.html#NoSelection)<br>[Browse privately › A private page](mock/index.html#Private) | 未選択時はPrivate Browsingと，履歴と作業領域にページが残らないことを説明する1文を表示する．Libraryと＋を残す．複数の窓がTodayの行を共有するため削除注記を置かない． | FR-007 |
| SQ-6 | [Recover a page › Offline](mock/index.html#Offline)<br>[Recover a page › Name not resolved](mock/index.html#DNS)<br>[Recover a page › Connection refused](mock/index.html#Refused) | 専用画面はオフラインと2種類の名前解決エラーに限る．接続拒否，時間切れ，リセットは現在Chromiumの画面を使う．専用画面の対象だけを広げると，DNSエラーと誤表示する． | FR-005 |
| SQ-7 | [Update › Restart to Update](mock/index.html#Ready) | AboutのRestart to Updateと更新ダイアログを使い，U20の常設の再起動通知は出さない． | FR-008 |
| SQ-8 | [Open a page › Pointer over Reef](mock/index.html#Hover)<br>[Open a page › Search and tabs](mock/index.html#Query) | Returnの対象に強調色，ホバーに8%の塗りを使う．枠線はU20の1ptに対し現行の2ptとした． | FR-002 |
| SQ-9 | [Find on a page › Empty field](mock/index.html#Find)<br>[Find on a page › First match](mock/index.html#Count) | ページ内検索はページの上端と右端から8 pt内側に置く． | FR-004 |
| SQ-11 | [Run a command › Space and folder rows](mock/index.html#Travel)<br>[Run a command › Reopen closed tab](mock/index.html#Restore) | Reopen Closed Tabで直近の項目を戻し，Switch to，Go to，Move Tab toを行名に残す．個別の復元はライブラリで扱う． | FR-002 |

### 2026-12-13のdesignの決定

| ID | 画面 | 決定 | 要件 |
|---|---|---|---|
| SQ-10 | [Browse privately › Private crash · previous label](mock/index.html#CurrentCrash)<br>[Browse privately › Private crash · approved label](mock/index.html#PrivateCrash)<br>[Undo a batch › Tabs archived · previous announcement](mock/index.html#Batch)<br>[Undo a batch › Tabs archived · approved announcement](mock/index.html#BatchProposal) | 私用タブのクラッシュ画面では，アーカイブせずに閉じるため，ボタン名を **Close Tab** とする．一括操作の通知は表示した文に「Undo available.」を続けて読み上げる．Clear では「Tabs cleared. Undo available.」，Archive Tabs Below では「Tabs archived. Undo available.」とする． | FR-005 / FR-008 |

「previous」の2画面は修正前との比較用である．私用タブのボタン名と読み上げ要求は単体テストで確認した．実際の私用窓でのクラッシュ表示と音声は未確認である．

## 要件

### 機能要件

- **FR-001** New Tabは移動の確定時にTodayに追加する．Edit URLではアドレスを選択する．ここでも検索専用のFocus SearchでもReturnは同じタブ，⌘Returnは新しいタブで開く．検索に失敗しても編集できる．準備中の入力を受け付け，Returnは準備後に実行する．Escで元の窓に戻る．

- **FR-002** 空欄では今のスペースの最近の別タブを最大5件，TodayとPinnedに分けて示す．入力後はSearchかOpen URL，名前か単語の先頭が合う最上位のコマンド，タブ，履歴，残りのコマンドの順とする．同じアドレスはまとめる．スペース，フォルダ，移動は繰り上げない．移動は同じプロファイル内に限る．該当するパスワードや翻訳の操作は先頭行があれば2行目に置く．パスワードの提案は空欄でも表示し，最近のタブがなければ先頭に置く．ローカルの候補は最大5件とする．検索候補が有効で欄の位置が動かなければ重複を除き最大3件を追加する．矢印だけが欄の表示を変える．ホバーしてもReturnの対象は変わらない．クリックはその行を実行する．

- **FR-003** 現在のタブと同じ分割のメンバーを除き，最大5件を窓の中央に並べる．短押しなら直接切り替え，150msで即座に一覧を表示する．現在のキー割り当てで両方向に循環し，Controlを離すと確定，Escで取り消す．156×104ptの画像がなければ大きなファビコンか地球の記号を使う．about:blankとabout:srcdocの確定時に画像を破棄する．

- **FR-004** 高さ40 ptの検索欄を操作中のページの上端と右端から8 pt内側に置く．結果が届くまで件数は空欄とする．初回を含め250ms後も検索中の場合だけスピナーを出す．右寄せの件数か赤いNot foundを表示し，変化をVoiceOverに通知する．入力が空か0件なら両矢印を無効にする．編集，完了，閉じる操作でスピナーを止める．

- **FR-005** オフラインと2種類のDNSエラーにはホスト，エラーコード，Try Againを表示する．他の接続エラーと証明書にはブラウザの標準画面を使う．クラッシュした行に警告を付け，再読み込みを提示する．通常のTodayはアーカイブし，読み込み済みのピンとお気に入り，私用タブは閉じる．ピンとお気に入りの登録は残す．

- **FR-006** 転送されたリンクごとにLittle Windowを開く．アドレスがない間はOpenを無効にする．⌘Lはその窓で編集し，⌘Oは強調された既定の移動先を使う．絞り込んだ移動先はその回だけ使う．ページを状態ごとTodayへ移し，設定に従って閉じるか空の窓を開き直す．元の通常窓がある場合だけ別のプロファイルで開き直す．成功まで元を保つ．利用者が開いたページは閉じるときに1回だけアーカイブする．空白と移動済みのページは除く．起動時には復元しない．

- **FR-007** ページが開くポップアップはプロファイルと親との通信を保ち，ドラッグできる48ptのバーの下に指定寸法のページを置く．プロファイルを変えると通信は切れる．私用のポップアップには読み取り専用のアドレスとマスクを出す．いずれも位置や寸法を保存せず，アーカイブしない．同じ私用プロファイルの窓ではTodayの行を共有する．暗いToday一覧を使い，通常の履歴，検索サービスの候補，保存済みアイコンの検索を除く．最後のタブで窓を閉じる．Clearは取り消せない．最後の窓が閉じたら作業領域を解放する．

- **FR-008** 次の通知で同じ窓の通知を置き換える．通常窓とLittle Windowでは高さ40ptの通知に14ptのリンクアイコンとLink copiedを2秒間表示し，VoiceOverにLink copiedの読み上げを要求する．ClearとArchive Tabs Belowは直近の一括操作を5秒以内に1回だけ取り消せる．通知の置換後もEditから取り消せる．⌘Zはページで使う．変更のない行を未読み込みで元の順に戻し，分割のメンバーと選択を復元する．読み上げを表示に合わせる．履歴の削除失敗は該当プロファイルの各窓のドック上に解決か非表示まで出す．再起動はAboutか更新ダイアログで提示する．

### 主な対象

候補は移動先か操作を表す．選択と通知は窓ごとに，履歴はプロファイルごとに管理する．取り消しの対象は一括操作した行と元の順序である．

## 成功条件

### 測定できる結果

- **SC-001** ホバー後のReturn，クリック，矢印で選んでからの更新の3例すべてで対象だけを開く．取り消すとタブの変更は0件である．

- **SC-002** 一致数3件，1件，0件を正しく示し，スピナーが残らない．再試行は1ページだけに作用する．Close Tabの後もすべてのピンが残る．

- **SC-003** 通常の履歴とアーカイブに私用の行が0件である．移動成功時にTodayに1件追加し，拒否時は追加しない．2種類の一括操作とも期限内に取り消せ，期限後は取り消せない．

## 前提

私用窓の例はNew Tabが1件ある状態から始める．Edit URLは欄を消した時点から描き，そこで初めてアドレスを入力する．閉じると元の通常窓が残る．Focus Searchはどちらの確定キーも初回に失敗し，再試行で成功する例とした．候補が届く前から入力できる．検索候補が有効ならローカルの結果の下に検索サービスの候補が加わる場合がある．Little Windowの例は入力したアドレスだけを使う．[§7](../../docs/architecture.ja.md#7-macos-の-ui)と[比較表](../../docs/mock-parity.ja.md#ページ別の照合結果)を参照する．§7の行数の上限とエラー画面の対象はSQ-2とSQ-6に従う．読み上げはアプリが指定する文言であり，実際の音声は未検証である．私用の3行は未選択の例であり，最後のタブを閉じた結果ではない．比較表どおり私用窓ではスペース切替を隠し，Libraryと＋を残す．Libraryでは今回のダウンロードを表示できる．Aで決めた幅240ptで4枠，塗り8%を保つ．ライブラリはBで扱う．設定とブラウザのダイアログは該当箇所だけを示す．Playでは欄を押して例を入力し，ヒントでキー操作を試す．ページを押して時間を進める．実際の通信やシステム操作は行わない．
