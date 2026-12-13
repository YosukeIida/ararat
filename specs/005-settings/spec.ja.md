# 機能仕様書　設定

**ブランチ**　`docs/settings-flow`

**作成日**　2026-12-13

**状態**　草案

**依頼**　U20のEと現行の設定画面，ページ上のパスワード確認を照合する．

## 利用場面とテスト

### 利用場面1　設定を探して変更する（優先度P1）

**優先する理由**　別のプロファイルやスペースの設定を変えずに，目的の項目を開く．

**単独での確認**　スペースとプロファイルを2つずつ用意し，Harborから設定を開いてGeneralに移る．幅を検索し，検索を解除してLookを開く．

**受け入れ条件**

1. Generalで検索して該当しなければ詳細を保つ．Returnで候補を開くと対象行が強調され，検索語を消すと一覧に戻る．
2. 起動時の動作と候補の表示を切り替え，Darkを選び，幅を戻す．幅が173 ptとなり，今のスペースに指定の間隔が表示される．
3. 検索エンジンを1件変え，プロファイル削除を取り消す．Lookから現在のスペースへ進む．空の名前を拒否し，最後のスペースは削除できない．
4. ルール変更後，一致するリンクは最初の該当先に，一致しないリンクは既定の送り先になる．割り当て済みのキーは2度目に移り，予約キーは拒否される．

### 利用場面2　プロファイルのデータを管理する（優先度P2）

**優先する理由**　サイトや拡張機能に許可する内容を確かめる．

**単独での確認**　架空のログイン情報と別のプロファイル，サイトの例外1件を使う．

**受け入れ条件**

1. 消去を取り消した後，直近1時間の履歴だけを消す．他の項目，別のプロファイル，タブ，アーカイブは残る．カメラをリセットすると既定値に戻る．
2. 拡張機能の対象を切り替えて追加候補を調べる．新しい権限を断ると確認待ちのままになる．
3. 認証失敗後に再試行する．ログイン情報を追加し，両欄を編集してHideでパスワードだけを破棄する．削除を取り消すと名前の編集が残る．ページ上ではNot Nowで更新を見送る．
4. サイトのClear…で取り消すとログイン状態が続く．確定するとそのサイトからサインアウトし，別のドメインのデータは残る．
5. Installを押し，処理中はボタンが無効になることを確かめる．失敗したら再試行する．
6. Passwordsの一覧に共通の鍵アイコンがあり，スクロールすると見出しが薄くなることを確かめる．絞り込み後の詳細や空の一覧から開いた追加画面で，内容を変えずにBackを1回押すと元の一覧に戻り，もう1回押すとPasswordsを離れる．ログイン情報を編集するか新規入力してからBackを押す．Keep Editingで入力は残り，Discardで元の一覧に戻る．保存後は設定の履歴から編集画面を開けないことを確かめる．

### 利用場面3　Macを接続し，更新を確認する（優先度P3）

**優先する理由**　初回の統合内容を確かめ，中断から復帰する．

**単独での確認**　新しいグループ，一時停止したMac，更新できるAraratを使う．

**受け入れ条件**

1. 統合を保留し，対応付けを確認して承認する．認証後に復旧フレーズを記録し，ペアリング前に相手のIDを照合する．中継先が拒否しても手元の編集は残る．
2. 確認失敗後に再試行する．準備が整うと再起動を選べる．開発版では更新操作を使えない．

### 境界条件

検索エンジンの取得失敗，最後のプロファイル，キーの拒否，更新不可のいずれでも，他の設定は使える．認証に成功しても保存済みの一覧は空の場合がある．

## Screens（画面）

| 画面 | 利用場面 | 表示状態 | Mock |
|---|---|---|---|
| 起動と検索候補 | 1 | 既定のブラウザ，起動，検索候補，取り込み，Peek，ダウンロード | [mock](mock/index.html#General) |
| 設定内の検索 | 1 | 候補，強調，該当なし | [mock](mock/index.html#Search) |
| 外観 | 1 | テーマとスペースの外観 | [mock](mock/index.html#Appearance) |
| タブ | 1 | 幅のリセットと自動アーカイブの間隔 | [mock](mock/index.html#Tabs) |
| キー割り当て | 1 | 記録，競合，拒否，リセット | [mock](mock/index.html#Shortcuts) |
| スペース | 1 | 順序，方向，詳細，削除 | [mock](mock/index.html#Spaces) |
| 最後のスペース | 1 | 削除不可 | [mock](mock/index.html#Last) |
| プロファイル | 1 | 名前，検索エンジン，スペース作成，削除 | [mock](mock/index.html#Profiles) |
| 検索エンジン | 1 | 変更失敗 | [mock](mock/index.html#EngineError) |
| 削除失敗 | 1 | 削除の再試行 | [mock](mock/index.html#DeleteFailed) |
| リンクの振り分け | 1 | ルールとテスト | [mock](mock/index.html#Air) |
| 小窓 | 1 | 共通キーと送り先 | [mock](mock/index.html#Little) |
| プライバシー | 2 | 保持期間と消去範囲 | [mock](mock/index.html#Privacy) |
| サイト | 2 | 既定値，例外，リセット | [mock](mock/index.html#Websites) |
| 拡張機能 | 2 | 対象，権限確認，インストール | [mock](mock/index.html#Extensions) |
| パスワード | 2 | 解除，検索，追加，編集 | [mock](mock/index.html#Passwords) |
| 認証失敗 | 2 | 解除の再試行 | [mock](mock/index.html#Denied) |
| 生体認証未確認 | 2 | 入力用スイッチなし | [mock](mock/index.html#NoBio) |
| 読み込み失敗 | 2 | 一覧取得不可 | [mock](mock/index.html#LoadFailed) |
| 保存確認 | 2 | ページでの確認と取り消し | [mock](mock/index.html#SavePrompt) |
| 更新確認 | 2 | 登録済みのアカウント | [mock](mock/index.html#UpdatePrompt) |
| 自動保存 | 2 | 自動保存の通知 | [mock](mock/index.html#AutoSaved) |
| 同期 | 3 | 設定，対応付け，初回統合 | [mock](mock/index.html#Sync) |
| 同期対象外 | 3 | 利用不可 | [mock](mock/index.html#Unavailable) |
| 同期一時停止 | 3 | 端末に変更を保持 | [mock](mock/index.html#Paused) |
| 復元済みの端末 | 3 | 書き込み元の交代 | [mock](mock/index.html#Restored) |
| バージョン | 3 | 確認とダウンロード | [mock](mock/index.html#About) |
| 開発版 | 3 | 更新不可 | [mock](mock/index.html#Dev) |
| 最新版 | 3 | 更新なし | [mock](mock/index.html#Current) |
| 互換性 | 3 | 対応版なし | [mock](mock/index.html#Incompatible) |
| 進捗 | 3 | 総量不明 | [mock](mock/index.html#Unknown) |
| 更新失敗 | 3 | 再確認 | [mock](mock/index.html#Failed) |
| 現在のスペース | 1 | 設定を開いた直後の表示とページ移動 | [mock](mock/index.html#Space) |
| 削除不可 | 1 | プロファイル削除の完了まで必要 | [mock](mock/index.html#Protected) |
| 読み込み中 | 1 | 候補を取得中 | [mock](mock/index.html#LoadingEngine) |
| 最後のプロファイル | 1 | 削除不可 | [mock](mock/index.html#LastProfile) |
| 保留中 | 1 | 保留中の削除を中止 | [mock](mock/index.html#Blocked) |
| ページ終了待ち | 1 | 中止または待機 | [mock](mock/index.html#Closing) |
| ルールなし | 1 | 既定の送り先 | [mock](mock/index.html#NoRoutes) |
| キーの重複 | 1 | 割り当ての競合 | [mock](mock/index.html#Conflict) |
| サイト一覧 | 2 | 例外 | [mock](mock/index.html#Sites) |
| サイト別設定 | 2 | All Site Settingsから開く画面 | [mock](mock/index.html#Site) |
| 翻訳の除外 | 2 | 権限の例外なし | [mock](mock/index.html#TranslationOnly) |
| サイトなし | 2 | 個別設定なし | [mock](mock/index.html#EmptySites) |
| 消去失敗 | 2 | 一部を消去できない | [mock](mock/index.html#ClearError) |
| 拡張機能なし | 2 | 別のプロファイルから追加 | [mock](mock/index.html#EmptyExtensions) |
| インストール失敗 | 2 | 追加を再試行 | [mock](mock/index.html#InstallFailed) |
| 保存なし | 2 | 最初の1件を追加 | [mock](mock/index.html#Empty) |
| 追加失敗 | 2 | 修正して保存 | [mock](mock/index.html#AddError) |
| 自動更新 | 2 | 自動更新の通知 | [mock](mock/index.html#AutoUpdated) |
| 接続承認 | 3 | 端末IDを照合 | [mock](mock/index.html#Approval) |
| 端末認証失敗 | 3 | フレーズを非表示に保つ | [mock](mock/index.html#AuthError) |
| 送り先の消失 | 1 | 削除済みのスペースを別の宛先に変更 | [mock](mock/index.html#MissingRoute) |
| 最初の一覧 | 1 | 履歴の先頭 | [mock](mock/index.html#FirstSpaces) |
| 検索エンジンなし | 1 | 選択不可 | [mock](mock/index.html#NoEngine) |
| 入力時の認証設定 | 2 | 認証失敗時は変更前の値を維持 | [mock](mock/index.html#FillDenied) |

## 画面の決定

2026-12-14にownerがdesignの推奨を承認した．SQ-2は先に決定済みである．Stage 1には承認後の動作を描いた．SQ-3，SQ-5，SQ-7，SQ-8は製品への実装と検証を待つ．

| ID | 画面 | 決定 | 利用場面 |
|---|---|---|---|
| SQ-1 | [Find a setting › General](mock/index.html#General) · [Find a setting › Already default](mock/index.html#Default) | 既定になる前は「Ararat opens links from other apps」とMake Defaultを表示する．既定になると副題で状態を示し，ボタンを隠す． | 1 |
| SQ-2 | [Route external links › Air Traffic Control](mock/index.html#Air) | 他のアプリから受け取ったリンクはすでに振り分けているため，`574c2726`の副題「Links other apps hand to Ararat follow these routes.」を使う． | 1 |
| SQ-3 | [Manage site permissions › Site exceptions](mock/index.html#Site) · [Manage site permissions › Confirm site data removal](mock/index.html#ConfirmSite) | Clear…の表記を残し，サイトデータを消去する前に確認する．サインアウトを取り消せないためである．現行版は押すとすぐに消去する． | 2 |
| SQ-4 | [Manage spaces › Harbor](mock/index.html#Space) · [Manage spaces › Confirm deletion](mock/index.html#DeleteSpace) | お気に入りは確認画面だけに明記する．削除するとお気に入り，固定タブ，Todayのタブがアーカイブに移る． | 1 |
| SQ-5 | [Edit a sign-in › Masked sign-in](mock/index.html#Detail) · [Edit a sign-in › Add password](mock/index.html#Add) · [Discard unsaved sign-in changes › Discard changes from Both fields edited](mock/index.html#DiscardEdited) · [Unlock saved sign-ins › Left passwords and locked](mock/index.html#PasswordBack) | 詳細と追加を設定の履歴に含める．変更がなければツールバーのBackでそのまま一覧に戻る．未保存の編集や新規入力があればDiscard changes?を表示する．追加画面で入力後にCancelを押したときも同じ確認を出す．Discardで一覧に戻り，Keep Editingで入力を保つ．保存後は編集画面を設定の履歴から外す．現行版ではBackでPasswordsを離れて再施錠する． | 2 |
| SQ-6 | [Set up sync › Set up sync](mock/index.html#Sync) · [Set up sync › Deployment details](mock/index.html#Create) · [Manage synced Macs › Devices](mock/index.html#Devices) | 中継先，世代，運用者の公開鍵を表示する．未実装の同期項目の選択，サーバー変更，同期停止は設けない． | 3 |
| SQ-7 | [Manage extensions › No extensions](mock/index.html#EmptyExtensions) · [Manage extensions › Installing](mock/index.html#Installing) | Installed in Other ProfilesのInstallはボタンにする．現行のスイッチでは，一度だけ行うインストールをオフにできるように見える． | 2 |
| SQ-8 | [Unlock saved sign-ins › Locked passwords](mock/index.html#Passwords) · [Unlock saved sign-ins › Scrolled passwords](mock/index.html#SavedScrolled) | 共通の56 ptの`key`アイコンを使い，スクロールすると見出しを薄くする．現行のPasswordsは`key.fill`付きの専用見出しを使う．スクロールするとツールバーに題が現れ，ページ内の見出しの不透明度は変わらない． | 2 |

## 要件

### 機能要件

- **FR-001** 14画面を一覧から開ける．前後に移動でき，検索結果は画面ごとにまとめる．矢印とReturnで選んだ行を強調する．

- **FR-002** 既定ブラウザ，起動と終了，検索候補の送信先，利用可能な取り込み，Peek，ダウンロードを示す．テーマ，スペースの外観，行とツールチップの表示，幅，アーカイブ間隔を個別に設定できる．

- **FR-003** 検索エンジンはプロファイルごとに選ぶ．削除前に確認し，実行できない理由を示す．スペースの所属は読み取り専用とする．順序と方向，リンクのテスト，小窓の動作，キーの再割り当てと拒否理由を示す．

- **FR-004** 全体のプライバシー設定とプロファイル別の消去を分ける．未選択ならClearを無効にする．サイトの例外，翻訳の除外，サイトデータ消去，権限リセットを区別する．Clear…で対象サイトとサインアウトの警告を示す．取り消すとデータは残り，確定したときだけ消去する．

- **FR-005** 拡張機能の追加と権限確認は選択したプロファイルに限る．認証するまで保存済みの一覧を隠す．入力時の認証設定を変える際は再認証する．ページ上では伏せ字で確認し，一覧では検索，表示，編集，削除の確認ができる．追加はInstallボタンで行い，処理中は無効にする．Passwordsでは共通の鍵アイコンを使い，スクロールすると見出しを薄くする．詳細と追加で変更がなければ，ツールバーのBackで絞り込みを保ったまま解錠済みの一覧に戻る．未保存の編集や新規入力があればDiscard changes?を表示する．追加画面で入力後にCancelを押したときも同じ確認を出す．Discardで一覧に戻り，Keep Editingで入力を保つ．保存に成功したら一覧に戻り，編集画面を設定の履歴から外す．

- **FR-006** 接続情報と初回統合の承認を求める．グループ作成，ペアリング，フレーズによる復旧の過程で競合と対応付けを確認できる．

- **FR-007** 承認や削除の前に端末を識別できる．利用不可，一時停止，復元済みの状態を区別する．

- **FR-008** バージョン，更新の有無，進捗，再試行，自動確認，謝辞を示す．

### 主な対象

プロファイルにはスペース，ログイン情報，サイトのルールが属する．ルートはURLの条件と送り先を結ぶ．同期グループは端末と，確認済みのローカルデータと共有データの対応を記録する．

## 成功条件

### 測定項目

- **SC-001** Generalから全14画面に到達できる．テスト用リンク2件が想定の宛先になり，他のプロファイルの検索エンジンは1件も変わらない．

- **SC-002** 認証拒否後に見える保存済みの行は0件とする．2つの編集のうち1つだけを破棄し，消去は選択した項目とプロファイルに限る．

- **SC-003** 承認前に有効になるグループは0件とする．一時停止中は手元の変更をすべて保持する．更新の10状態のうち準備完了時だけ再起動を示す．

## 前提

設定メニュー，`⌘,`，Space Settingsは表示中のスペースを開く．対象が消えたときやManage Spacesでは一覧を開く．プライベート窓からは通常の設定を開く．開き直しても履歴は残る．

All Site SettingsではWebsitesの上にサイト詳細を開く．ブラウザのパスワード管理からはPasswordsを開く．Passwordsを離れるか設定を閉じると再施錠し，未保存の編集は確認なしで消える．同じ画面の検索結果を開いても編集は消える．

Arcの取り込みはGeneralとコマンドバーから始め，取り込み画面でPasswordsを選ぶ．設定の検索結果をクリックすると取り込みの行を強調し，Returnなら取り込みも始める．

上の決定を`4368f242`の動作，[§7](../../docs/architecture.md#7-macos-ui)，[比較表](../../docs/mock-parity.ja.md)より優先する．第8段階の予定と記載された同期はすでに利用できる．コンテンツの遮断は拡張機能に任せる．編集後にSave Changesが現れる．

Playは架空のデータを使う．入力欄で例文を入れ，スクロール位置を押して表示範囲を変え，処理中の画面，待機メッセージ，更新の見出しを押して先へ進む．外部ダイアログでの選択結果は例示する．左の一覧では独立した例を開く．OSのダイアログ，取り込みとLookの編集，通信，再起動は対象外とする．


### U20と異なる点

Tabsで幅を戻すと173 ptになる．240 ptは比較用の幅である．Aの決定に従い，お気に入りは228 pt未満で2列，それ以上で4列とし，ホバー，押下，選択の塗りは8%を保つ．BのLibraryは417 ptで，窓幅667 pt未満では一覧だけが縮む．これらの画面はAとBで扱う．

GeneralのMake Defaultは既定でないときだけ表示する．保存先はフォルダ名で示す．検索エンジンはProfilesで選ぶ．スペルチェックとページズーム，PrivacyのProtection，ExtensionsのAdd from ArcとFind moreは現行画面にない．

履歴の消去は期間を5種類から選ぶ．対象は表示中のプロファイルの履歴，Cookieとサイトデータ，キャッシュである．拡張機能とプロファイルの削除，閲覧データとサイトデータの消去では確認を重ねず，ReturnとEscで取り消す．サイトの権限をリセットすると詳細に翻訳，Reset，Clear…が残る．HTTPSの例外があるサイトでは自動ピクチャインピクチャにも個別の設定があり，Use defaultを選べる．

スペースを削除すると，お気に入り，固定タブ，Todayのタブがアーカイブに移る．削除したスペースに履歴から戻ると一覧を表示する．プロファイルの削除に必要なスペースは削除できない．

履歴はSpacesから始まる．ProfilesのManage Spacesで一覧を開き，BackでProfilesへ戻る．スペースの矢印は両端で止まる．Playでは履歴が決まる操作だけに戻り先を設定した．

Fill passwordsを変えるときは端末で再認証する．成功すれば切り替わり，失敗すれば元の値のままエラーが出る．ペアリングを依頼するMacではDevicesの下にPair a Macが現れる．参加するMacでは取り消すとコードが消える．
