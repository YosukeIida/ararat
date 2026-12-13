# 機能仕様書　スペースの外観とArcからの読み込み

**ブランチ**　`docs/look-import-onboarding-flow`

**作成日**　2026-12-13

**状態**　草案

**依頼**　U20のFの7枚と，現行のLook編集画面および任意で開く初回案内を照合する．

## 利用場面とテスト

### 利用場面1　外観でスペースを見分ける（優先度P1）

**優先する理由**　ページの配色を保ったまま，スペースを見分けたい．

**単独テスト**　HarborとRidgeを用意し，スペース名，Dock，設定の順に開く．

**受け入れ条件**

1. HarborのEdit Look…で2色追加する．プリセットのページを切り替えてRoseを選んでも3色のままである．選択中の点を削除する．別の点をドラッグ中に閉じて開き直すと，直前に確定した色が残る．
2. AppearanceのLookから開いたスペースの強調表示を確認する．色を変更して閉じ，色見本を確認する．同じ配色でAuto，Light，Darkを比較し，浮動サイドバーでも確認する．
3. Transparencyを100%からGlassに進めて戻す．Grainを0%，5%，50%，100%で比較する．Use for All SpacesをCancelで取り消し，再度開いてEscapeで取り消す．その都度，両方の配色が変わらないことを確認する．再度選んで適用を確定し，HarborのLookをリセットしてもRidgeの配色は残る．保存に失敗したらエラーと保存済みの配色を確認する．

### 利用場面2　Arcから読み込む項目を選ぶ（優先度P1）

**優先する理由**　再度読み込むとスペースが追加されるかを事前に知りたい．

**単独テスト**　架空のプロファイルを2件用意し，ワークスペースを読み込んでから再度試す．

**受け入れ条件**

1. GeneralのImport…と通常のコマンドバーのImport from Arc…を別々に試す．どちらも直接項目の選択に進む．閉じると前者はGeneral，後者はブラウザに戻る．選択時にArcが見つからなければエラーを確認する．
2. 初回と再読み込みで選択状態を比べる．全項目を外してからHistoryだけを選び，Importの有効状態とプロファイル名，ピン数を確認する．読み込み先がないプロファイルは除外する．
3. Arcがインストール済みでサイドバーのファイルがない場合に，Arcを一度起動する案内を確認する．Copy Detailsで理由をコピーし，修復後に再試行するか終了する．ショートカットを読めない場合は途中で確認を求めず，最後の報告にだけファイル名が出る．任意ファイルがない場合は警告が出ないことを確かめる．

### 利用場面3　読み込み結果を確かめる（優先度P2）

**優先する理由**　再試行の前に，どこまで読み込めたかを把握したい．

**単独テスト**　既定ブラウザの変更を希望する場合とNot Nowを選ぶ場合を，架空のOS応答で試す．

**受け入れ条件**

1. ワークスペースとブラウザデータの進捗を確認する．Arc Safe Storageへのアクセスを拒否し，次のプロファイルでパスワードを読み飛ばしたことを確認する．別の試行では許可し，重複と競合の件数を確認する．
2. 既存のスペースがある状態で読み込み元と結果を照合し，最終行までスクロールして続行する．OSの確認は完了後に出る．Not Nowを選んだ場合は出ない．
3. 途中で停止したら再試行する．何も読み込まなかった場合と一部を保存した可能性がある場合で終了操作を比べる．
4. 処理中に閉じ，途中で開けば進捗，閉じたまま完了してから開けば除外や拒否を含む同じ結果が出ることを確認する．希望した既定変更の確認は1回だけ出る．Continueを押して開き直し，項目選択から新しい取り込みを始められることを確かめる．

### 境界条件

読み込んだグラデーションの各点は半径が異なることがある．回転時は個々の半径を保ち，ドラッグか半径の変更でそろえる．進捗画面を閉じても処理は続き，再度開くと同じ処理が見える．存在しない任意ファイルは警告せずに飛ばす．Workspaceを取り込む場合に限り，読めない任意ファイルを最後の報告に載せる．プロファイル名の一覧が壊れているとディレクトリ名を表示することがある．

## Screens（画面）

| 画面 | 利用場面 | 表示状態 | Mock |
|---|---|---|---|
| Open a Look | 1 | スペース名とDockのメニュー | [mock](mock/index.html#Sidebar) |
| Find a space | 1 | テーマと使用中のスペース | [mock](mock/index.html#Appearance) |
| Choose colours | 1 | ダーク表示 | [mock](mock/index.html#Night) |
| Choose colours | 1 | 読み込んだ色の半径 | [mock](mock/index.html#Imported) |
| Open a Look | 1 | 保存の失敗 | [mock](mock/index.html#Failure) |
| Share a Look | 1 | 一部のスペースで保存に失敗 | [mock](mock/index.html#Mixed) |
| Compare sidebars | 1 | 浮動サイドバー | [mock](mock/index.html#Floating) |
| Compare sidebars | 1 | 透明度を下げた状態 | [mock](mock/index.html#Reduced) |
| Compare sidebars | 1 | AutoのSky | [mock](mock/index.html#AutoSky) |
| Compare sidebars | 1 | AutoのOrange | [mock](mock/index.html#AutoOrange) |
| Compare sidebars | 1 | AutoのViolet | [mock](mock/index.html#AutoViolet) |
| Compare sidebars | 1 | AutoのGreen | [mock](mock/index.html#AutoGreen) |
| Compare sidebars | 1 | AutoのRose | [mock](mock/index.html#AutoRose) |
| Compare sidebars | 1 | AutoのSlate | [mock](mock/index.html#AutoSlate) |
| Compare sidebars | 1 | DarkのSky | [mock](mock/index.html#DarkSky) |
| Compare sidebars | 1 | DarkのOrange | [mock](mock/index.html#DarkOrange) |
| Compare sidebars | 1 | DarkのViolet | [mock](mock/index.html#DarkViolet) |
| Compare sidebars | 1 | DarkのGreen | [mock](mock/index.html#DarkGreen) |
| Compare sidebars | 1 | DarkのRose | [mock](mock/index.html#DarkRose) |
| Compare sidebars | 1 | DarkのSlate | [mock](mock/index.html#DarkSlate) |
| Start an import | 2 | 読み込みボタン | [mock](mock/index.html#General) |
| Start an import | 2 | 読み込みコマンド | [mock](mock/index.html#Command) |
| Start an import | 2 | コマンドバーを閉じた状態 | [mock](mock/index.html#Browser) |
| Start an import | 2 | GeneralでArcが見つからない場合 | [mock](mock/index.html#NoGeneral) |
| Start an import | 2 | コマンドがない場合 | [mock](mock/index.html#NoCommand) |
| Enter from General | 2 | Generalで開始後にArcを削除 | [mock](mock/index.html#GGone) |
| Enter from General | 2 | 以前読み込んだスペースの検出 | [mock](mock/index.html#GRepeatReading) |
| Import via General | 3 | 登録済みの読み込み先が利用不可 | [mock](mock/index.html#GUnavailable) |
| Select data in General | 2 | Generalで再読み込み | [mock](mock/index.html#GRepeat3) |
| Enter from General | 2 | Generalで必須ファイルが読めない場合 | [mock](mock/index.html#GBadChoices) |
| Recover via General | 2 | GeneralでWorkspaceのみ選択し，ショートカットが読めない場合 | [mock](mock/index.html#GWarnCheck) |
| Recover via General | 3 | Generalで変更を希望せず読み込みが停止した場合 | [mock](mock/index.html#GStopped) |
| Recover via General | 3 | Generalで変更を希望せず保存結果が不明な場合 | [mock](mock/index.html#GStore) |
| Close during import via General | 3 | 非表示中に停止 | [mock](mock/index.html#GWorkStopped) |
| Close during import via General | 3 | 非表示中に保存結果が不明 | [mock](mock/index.html#GWorkStore) |
| Enter from Commands | 2 | Command barで開始後にArcを削除 | [mock](mock/index.html#CGone) |
| Enter from Commands | 2 | 以前読み込んだスペースの検出 | [mock](mock/index.html#CRepeatReading) |
| Import via Commands | 3 | 登録済みの読み込み先が利用不可 | [mock](mock/index.html#CUnavailable) |
| Select data in Commands | 2 | Command barで再読み込み | [mock](mock/index.html#CRepeat3) |
| Enter from Commands | 2 | Command barで必須ファイルが読めない場合 | [mock](mock/index.html#CBadChoices) |
| Recover via Commands | 2 | Command barでWorkspaceのみ選択し，ショートカットが読めない場合 | [mock](mock/index.html#CWarnCheck) |
| Recover via Commands | 3 | Command barで変更を希望せず読み込みが停止した場合 | [mock](mock/index.html#CStopped) |
| Recover via Commands | 3 | Command barで変更を希望せず保存結果が不明な場合 | [mock](mock/index.html#CStore) |
| Close during import via Commands | 3 | 非表示中に停止 | [mock](mock/index.html#CWorkStopped) |
| Close during import via Commands | 3 | 非表示中に保存結果が不明 | [mock](mock/index.html#CWorkStore) |

## 2026-12-14 owner 決定（design の推奨）

[計画](plan.ja.md)と[判断の根拠](research.ja.md)を参照．SQ-1〜4は実装済みで，VM検査9zzzb（`94854797`）で確認した．SQ-5はモックで承認済みであり，`fix/look-apply-confirm`（`dcf2c6d0`）に実装した．VMでの確認を待つ．

| ID | 画面 | 決定 | 実装 | 要件 |
|---|---|---|---|---|
| SQ-1 | [Start an import › Import available](mock/index.html#General)<br>[Start an import › Import command](mock/index.html#Command)<br>[Enter from General › Workspace + History + Passwords](mock/index.html#GPick7)<br>[Enter from Commands › Workspace + History + Passwords](mock/index.html#CPick7) | 両方ともWelcomeと読み込み元の確認を飛ばす．Arcが見つからなければ項目選択時に知らせる． | 両方の入口でWelcomeと取り込み元の確認を省いた．Arcが復旧してから再試行すると項目の選択に戻る． | FR-004 |
| SQ-2 | [Import via General › Importing workspace · Set as Default · Workspace + History + Passwords](mock/index.html#GSetWork7)<br>[Close during import via General › Hidden · Importing workspace · Set as Default · Workspace + History + Passwords](mock/index.html#GHiddenSetWork7)<br>[Close during import via General › Keychain while hidden · Set as Default · Workspace + History + Passwords](mock/index.html#GSetHiddenKey7)<br>[Close during import via General › System request without import window · Workspace + History + Passwords](mock/index.html#GBackgroundAskDone7)<br>[Close during import via General › Finished while hidden · Workspace + History + Passwords](mock/index.html#GFinishedDone7)<br>[Close during import via Commands › Resume · Importing workspace · Not Now · Workspace](mock/index.html#CResumeWork4)<br>[Close during import via Commands › Finished while hidden · Workspace](mock/index.html#CFinishedDone4) | 非表示でも続け，開き直すと結果を表示する．希望した既定変更の確認は維持する． | 完了後に開き直すと結果が戻り，Continueで消える．既定ブラウザー変更の依頼は1回だけ行う． | FR-006 |
| SQ-3 | [Recover via General › Optional file check](mock/index.html#GWarnCheck)<br>[Recover via General › Report · skipped file](mock/index.html#GSibling)<br>[Import via General › Report · Workspace](mock/index.html#GDone4) | U20に合わせ，Workspaceを取り込む場合に限り，読めない任意ファイルを最後の報告に載せる．存在しない任意ファイルは警告せずに飛ばす． | 読めない任意ファイルはWorkspaceの報告にだけ載せる．欠落だけなら警告しない． | FR-005 |
| SQ-4 | [Recover via General › Required file unavailable](mock/index.html#GUnreadable)<br>[Recover via General › Arc not found](mock/index.html#GAbsent) | 読み取りエラーの形を残し，サイドバーのファイルがなければ「Arcを一度起動してから，もう一度取り込む」と案内する． | サイドバーが見つからない理由に「Open Arc once, then try importing again.」を加えた．起動履歴は調べない． | FR-005 |
| SQ-5 | [Share a Look › Apply or reset](mock/index.html#Options)<br>[Share a Look › Confirm overwrite · RowLook](mock/index.html#OptionsConfirm)<br>[Share a Look › Applied to both spaces](mock/index.html#Applied)<br>[Share a Look › Partial failure](mock/index.html#Mixed) | 各スペースのLookを上書きすると元に戻せないため，適用前に確認する． | 保存前に編集画面の中で確認する．CancelとEscapeでは保存しない．承認後は順に保存し，途中で失敗しても保存済みの変更は残る． | FR-003 |

## 要件

### 機能要件

- **FR-001** スペース名またはDockからメニューを開き，Edit Look…でそのスペースを編集する．AppearanceのLookはSpacesで使用中のスペースを開き，色見本を強調する．メニューを閉じると編集画面か呼び出し元に戻り，編集画面を閉じると元のサイドバーかスペースの設定に戻る．スペースの外観はサイドバーだけに適用する．Autoは背景色に応じて文字色を選ぶ．ページと設定には全体のテーマを使う．
- **FR-002** 色は1〜3色とする．追加時は選択した点から120°進める．削除時は直前の点があれば選ぶ．各9色のプリセットを2ページに分け，色数を維持する．2色と3色では選択点を基準に，補色側は180°または−150°と+150°，類似色側は40°または−40°と+40°ずらす．各点は一緒に回転する．左右キーで5°回し，上下キーで半径を6 pt変える．音声操作でも同じ調整ができ，点の番号，色相，明度を読み上げる．
- **FR-003** 未設定時は1色，Transparency 55%，Grain 5%から始める．操作中は外観に反映し，離すと保存する．途中で閉じれば未確定の変更を破棄する．透明度100%で波形が平らになり，さらに進むと右端の円が点灯する．もう少し進むと触覚で1回知らせ，無着色のGlassに切り替わる．戻すと100%になる．キー操作では1%刻みで100%の次がGlassになる．値はドラッグ中に表示する．Grainは上から時計回りに5%刻みで100%まで調整する．透明度を下げる設定でも粒状感は残る．リセットはLookを解除する．一括適用の前に各スペースのLookを上書きすると元に戻せないことを伝える．キーボードとアクセシビリティの初期フォーカスはCancelに置く．確認中は編集画面の操作項目を無効にしてアクセシビリティツリーから隠し，確認を閉じると元に戻す．CancelとEscapeでは保存しない．確定後は順に保存し，成功した変更を残す．保存に失敗したスペースは以前の色に戻す．
- **FR-004** 起動時の案内は必須にしない．Arcがあるとき，Generalと通常のコマンドバーから共通のウィンドウを開く．コマンドはタイトルか単語の前方一致で検索する．Welcomeと読み込み元の確認を飛ばし，直接項目の選択に進む．スペース名，プロファイル，ピン数を表示する．ここでArcが見つからなければエラーを出す．確認中は選択できない．初回はWorkspace，History，Passwordsを選択する．以前読み込んだスペースとプロファイルが一致すればWorkspaceを外し，再度追加される旨を示す．読み込みには1項目以上を要する．
- **FR-005** Arcのデータは変更しない．履歴だけでもサイドバーを確認する．Arcがない場合と必須ファイルを読めない場合はCopy Details，Start Without Import，Try Againを表示する．再試行では読み込み元を再確認する．Arcがインストール済みでサイドバーのファイルがなければ，一度起動して再試行するよう案内する．起動履歴は推定しない．読める分を取り込む．存在しない任意ファイルは警告せずに飛ばす．Workspaceを取り込む場合に限り，読めない任意ファイルを最後の報告に載せる．項目を変えるには処理開始前に閉じて開き直す．
- **FR-006** Set as DefaultかNot Nowの選択を記録し，処理名と進捗の回転表示を出す．選択したワークスペースを先に処理し，対象プロファイルのブラウザデータを読み込む．変更を希望した場合だけ，読み込み完了後に1回macOSに依頼する．一部のファイルを除外して完了した場合も同様である．拒否すると既定は変わらない．処理中に閉じても，Generalとコマンドバーのどちらからでも進捗に戻れる．窓を閉じても処理を中止せず，Araratも終了しない．閉じたまま処理が終わった場合，どちらから開いても完了報告か失敗の内容を表示する．取り込みや既定変更の依頼は繰り返さない．Continueを押すか，表示中の報告を閉じると，保持していた報告を消す．次に開くと項目選択から始まる．閉じた状態でもパスワードの読み込み中にKeychainの確認が出る可能性がある．既定の変更を希望した場合はその後に確認が出る．どちらも模擬表示とする．
- **FR-007** 選択時にKeychainの確認が出る可能性を伝える．必要ならパスワードの読み込み中にmacOSがArc Safe Storageへのアクセスを求める．拒否後は再度要求せず，残りのパスワードを読み飛ばす．履歴は続行する．拒否，読み飛ばし，読み取り失敗，非対応，保存先の利用不可を区別する．サインイン状態，アーカイブ，拡張機能は対象外とする．
- **FR-008** 今回読み込んだスペース，ピン留めタブ，フォルダ，お気に入り，Look，ルートの件数を示す．Workspaceを外した場合は省く．該当する例外とプロファイル別の結果は折り返し，スクロールで読めるようにする．履歴の追加，既存，期限切れとパスワードの追加，既存，競合，除外を区別する．読み込み先がない場合と登録済みのプロファイルが使えない場合を区別する．ContinueでGeneralかコマンドバーを閉じたブラウザに戻る．書き込みが停止したらCopy Detailsと，確認済みデータを使うTry Againを出す．未反映ならStart Without Import，反映済みの可能性があればCloseを表示する．

### 主なデータ

スペースはプロファイルに属し，Lookを任意で持つ．読み込みごとに対象項目と既定ブラウザの希望を保持する．今回の結果にワークスペースの例外とプロファイル別の結果が含まれる．

## 成功条件

### 測定できる結果

- **SC-001** スペース名，Dock，設定のどこから開いても編集対象を特定でき，確定した変更と破棄したドラッグを見分けられる．
- **SC-002** 選択の8通りのうち7通りでImportが有効になる．除外されるプロファイルを予測でき，警告の対象ファイルを特定できる．
- **SC-003** 同じデータならGeneralとコマンドバーで6項目の件数が一致する．拒否と読み飛ばしを区別でき，完了前なら進捗に戻れる．完了時の既定変更の依頼は希望した場合が1回，Not Nowが0回である．閉じたまま完了しても，開き直すと同じ件数と除外理由が出る．

## 前提

[設計書の第7節](../../docs/architecture.md#7-macos-ui)と[照合表](../../docs/mock-parity.md#review-ledger)を参照した．モックでは架空のプロファイルとOS応答を使い，代表的な操作を示す．ドラッグ中の点を押して確定し，進捗画面を押して次に進む．閉じた後は開始元に戻ると仮定した．実行済みのコマンドバーは閉じている．Fの範囲外の設定やブラウザの操作部は表示例とする．

U20のリセット直後は0点だが，現行版は1点から始める．幅380 ptの中に340×300 ptの選択領域を置く．円の半径は150 pt，ハンドルの最大半径は134 ptである．ボタンの左右の余白はU20のF-Onboardingが片側14 pt，Swiftが16 ptである．幅240 ptではお気に入り3件を4列の左から並べ，背景に文字色を8%で使う．対象外のLibraryは専用の幅417 ptを維持する．

SQ-1以前のWelcomeは「on Chromium」を省き，読み込み元の説明はローカルファイルの扱いから対象項目に変わった．当時のArc行にラジオボタンとスペース数はなかった．選択はF-Onboardingに属する．記録名はonboarding-what-to-import，onboarding-progress，onboarding-doneである．onboarding-errorは事前確認の失敗を示す．処理中の停止は別画面である．U20の画面7「No Arc data found」にはBackがある．画面8は停止を示して任意ファイルのエラーを報告だけに載せる．SQ-3で読み込み前の警告を廃止した．最終画面では5点とも未点灯になる．3aはOSの確認に置き換わった．進捗にはCancelと行別件数がなく，Choose FolderとSave Reportも表示しない．

初回の例ではStudioもHomeも未登録とした．Workspaceを外すと両方を除外し，Keychainの確認は出ない．再読み込みの例ではStudioだけが登録済みで，Homeは除外する．Workspaceを選べば両方が対象になる．Lookの保存エラーは表示例で，実際には保存先が返した理由を表示する．
