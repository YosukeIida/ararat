# U20 モックとの照合

照合元は `~/.config/herdr-agent-team/ararat/reports/design-u20/u20mock/project` にあるオーナーの U20 プロジェクトである．各ページと併せて，`reports/design-u20` の `mock-decisions.md` と `ui-inventory.md` を参照する．図とオーナー決定が異なる場合は決定を優先する．このディレクトリには 76 ページがあり，Batch A のリンク 7 件に対応するページも同名で収録されている．

## トークンテストと構造検査

Swiftのテストは[照合表](research/mock-values.json)の値をアプリと比較する．比較しない項目には，オーナーの寸法規則など，照合表に理由を記載している．一つのCSS宣言が複数のトークンに対応したり，外観によって異なる値になったりする場合がある．

下の`census.py`は，分類が残っているCSS宣言の候補を数える．候補には，ページ間で共有する規則，注釈，インラインで指定した状態差，未実装画面の値も含むため，この件数は残りの候補数の上限であり，Swiftに対応付ける必要がある件数は未確定である．


```sh
MOCK_PROJECT="$HOME/.config/herdr-agent-team/ararat/reports/design-u20/u20mock/project"
direnv exec . env -u DEVELOPER_DIR -u SDKROOT swift test --package-path macos --no-parallel --filter MockParityTests
uv run --no-project python macos/scripts/mock-values/census.py "$MOCK_PROJECT"
```

VM では次のチェックを `--ararat-screen=<name>` で実行する．[画面チェックの実行例](architecture.ja.md)に従い，バンドル済みのアプリ，一時プロファイル，ワークスペースを用意する．

- サイドバーとウィンドウは `organize`，`header`，`space-name`，`sidebar-rows`，`today`，`folder-empty`，`create-space`，`dock`，`split-commands`，`split-focus`，`fullscreen`，`window-drag`，`urlfield`．
- ページとパネルは `keyboard`，`prompts`，`dialogs`，`downloads`，`ext-actions`，`site-controls`，`commandbar`，`errorpages`，`little-window`，`private-window`，`toasts`．
- 設定とオンボーディングは `settings-about`，`settings-air-traffic`，`settings-appearance`，`settings-extensions`，`settings-passwords`，`settings-frame`，`settings-toolbar`，`settings-general`，`settings-little-window`，`settings-privacy`，`settings-search`，`settings-shortcuts`，`settings-spaces`，`settings-tabs`，`settings-websites`，`look`，`onboarding`．

ページ内検索と Archive の撮影には，keyboard のメインチェックを `--ararat-keyboard-main-scope` 付きで実行する．

PNG と，拡張子以外のファイル名が同じ JSON を一緒に取得する．どちらも `$TMPDIR` に並べて書き出されるが，チェック結果の `images` には PNG のパスしか出ないので，同じ場所の `ararat-prompts-*.json` も一緒に持ってくる．JSON がないと，その検査項目は `missing capture` になり，座標は JSON にしかないので判定できない．JSON の座標はウィンドウ座標系で，単位は pt である．領域撮影の JSON には親ウィンドウのビュー階層が入る．サイドバー，分割セグメント，コマンドバー，タブ切り替え，Little Window，Downloads，設定の検査項目は [structure.json](../macos/scripts/mock-values/structure.json) に示す．AppKit のメニューとページ内の DOM の外観は PNG で確認する．

```sh
uv run --no-project python macos/scripts/mock-values/check_structure.py /path/to/copied/sidecars/*.json
# 1 回分だけを検査する場合は --screen split-focus とその JSON を渡す。
```

## 比較画像

ホストでモックをレンダリングする際は，VM から取得した PNG を指定する．スクリプトは PNG のピクセル寸法を読み，専用の一時プロファイルでヘッドレス Chrome を実行する．モックの縦横比を保ち，指定の寸法に収める．一つのページに見本が複数ある場合は，`--selector` で対象の CSS セレクタを指定する．両方のコマンドがworktreeの`.scratch/`に出力し，ファイルのパスを表示する．比較画像の左側がモック，右側が VM の撮影画像である．

```sh
VM_PNG=/path/to/copied/captures/split-focus-a.png
MOCK_PNG="$(uv run --no-project python -B macos/scripts/mock-values/render_mock.py "$MOCK_PROJECT/A-TabRows.dc.html" --capture "$VM_PNG")"
uv run --no-project python -B macos/scripts/mock-values/pair_pngs.py "$MOCK_PNG" "$VM_PNG"
```

## 資料と実装の相違

`B-Split.dc.html:20` は説明文でセグメントに言及しているが，図では分割行の背景全体を一つに塗っている．セグメントごとの背景は `A-TabRows.dc.html:79–82` で定義され，Swift もこの定義に従う．非フォーカス時の背景はライトとダークの両方でホバー色の CSS 変数を参照する．

[アーキテクチャ §7](architecture.ja.md) と Little Window のコードでは 46 pt をモック独自の値として扱っている．[Cra の Arc 調査](research/arc-dia-components.ja.md)と [Yab との比較](research/yab-values.ja.md)には Arc の値として 46 pt が記録されている．オーナーが 2026-11-23 に 48 pt と決めた．バーは 48 pt のままで，ボードが描くのは 46 px なので，照合表にはオーナーの 48 pt をその理由付きで記録し，引き続き 48 と比較する．

## ページ別の照合結果

VM チェック欄にはチェック名と段階，またはファイル名の接頭辞，UUID，拡張子を省いた撮影名を示す．画像判定は `973f57e` の reports/mockvisual-1 に基づき，再確認には `71ccd33` の reports/design-rowcontrast-1 を引用する．各判定の範囲は根拠欄に記す．承認済みの相違には記録された製品判断があり，同じ行に未解決の相違があれば，その行は未解決として扱う．

| モックページ | 要素 | VM チェック | 状態 | 根拠または確認事項 |
| --- | --- | --- | --- | --- |
| `A-BottomDock` | Library，追加メニュー，スペースセル | `dock (cells)` | 一致 | Library と + は dock にある．構造検査 library-dock は PASS．VM の実行 mp2（646da87，2026-11-19）．比較画像は Design の reports/design-mockparity-1/sheets にある． |
| `A-BottomDock` | 現在のスペースセルと他スペースのドット | `dock (cells, mid)` | 相違（承認済み） | VM capture design-rowcontrast-1, `dock-cells` と `dock-mid` で，現在のスペースの文字セルが残り，ほかがドットになることを確認した（決定 33）．オーナー承認済みの F 系ボードはライト 55%，ダーク 10% の背景と通常のラベル色を使い，A-BottomDock は 60%，13% とアクセント色の文字を描く． |
| `A-BottomDock` | 開いている Library の塗り | `keyboard-archive-list` | 一致 | 開いた時点のスペースの Look のアクセントで塗る（mock-decisions.md:33）． |
| `A-FavouriteTiles` | ファビコンタイル，読み込み，音声，未読マーク | `organize-first-favorite`，`organize-favorite-status` | 修正済み，VM 再確認待ち | 9zz5（`ec83baf4`）のmacOS 27.2.1と26.4で，`organize-first-favorite`のPNGとJSONには，Otherに「A」のタイルが1枚（157 × 47 pt）ある．`screen-organize+png.out`の`first_favorite_drop`と`separate_favorites`は，初回のドロップが成功し，同じプロファイルのWorkとOtherでお気に入りが分かれていることを示す．`organize-favorite-status`のPNGとJSONでは，Workの左のタイルを読み込み中に設定しても，20 ptの枠の中央に16 ptのファビコンが表示される．中央のタイルの右上に未読の点，右のタイルの右下にスピーカーがある（決定11–12）．保存済みファビコンはオフスクリーンでのみ検証済み．保存済みファビコン，Retinaでの拡大縮小，実際の状態変化，ミュート，VoiceOverのVM確認とU20原本との照合は未実施． |
| `A-FavouriteTiles` | お気に入りが空のときの領域 | `organize-empty-favorites` | 一致 | 判定は決定13に限る．9zz5（`ec83baf4`）のmacOS 27.2.1と26.4で，`screen-organize+png.out`の`images["empty-favorites"]`が示すPNGには，URL欄の下に同じプロファイルのスペース名「Other」が写り，お気に入りのタイルもプレースホルダーもない．同名のJSONでは，x = 8のURL欄の下端からスペース名の行の上端までの間隔は518 − (479 + 31) = 8 ptである． |
| `A-Folders` | 展開したフォルダ，空行，現在の行の保持 | `folder-empty (line, drop)` | 一致 | 空のフォルダに No tabs の行が出る．構造検査は PASS．VM の実行 mp2． |
| `A-Header` | 幅に応じたナビゲーションとツールチップ | `header-240`, `header-232`, `header-231`, `header-200`, `header-199`, `header-164`, `header-tooltip-toggle_sidebar`, `header-tooltip-back`, `header-tooltip-forward`, `header-tooltip-reload`, `header-loading`, `header-stopped` | 一致 | `header-240/232/231/200/199/164` とツールチップ，読み込み中の画像で，サイドバー切替の 232 pt，Reload の 200 pt，読み込み中の Stop，ショートカット付きのツールチップを確認した（決定 7–10）． |
| `A-Header` | ショートカット押下中と狭い幅でのオーバーフロー | `header-command`, `header-command-r`, `header-command-r-narrow`, `header-command-w` | 一致 | `header-command`，`header-command-r-narrow`，`header-command-w` で，キーとボタンの押下表示，狭幅時の … の押下背景，行の閉じるボタンの押下表示を確認した（決定 9–10）． |
| `A-Header` | ヘッダーのオーバーフローメニューのショートカット表示 | `header-overflow-menu` | 一致 | 実行9zzb（`aeadf781`，macOS 27.2.1と26.4）の`screen-header+png.out`で`images["overflow-menu"]`が示すPNGを目視で確認した．10項目のうち8項目にショートカットが右寄せで表示され，Clear CacheとClear Cookiesは灰色でキー表示がない．`conditions.menu`で項目の順序と既定キーの表示が一致した．`initial_state`で[設計書§7](architecture.ja.md)どおり`data:`ページで両項目が無効であることを確認した．その後，`clear_via_menu`と`clear`で`127.0.0.1`のHTTPページで両項目が有効になり，メニューから実行できることを確認した．両消去の実データの分離は未確認である． |
| `A-Layout` | サイドバーの配置 | `header-240` | 一致 | `header-240` で 240 pt のサイドバー，URL 欄，スペース名，Clear の手前で終わる Today の区切り線，New Tab，dock を確認した（決定 118）．お気に入りとピン留めのブロックは撮影待ちである． |
| `A-SpaceName` | 名前，シェブロン，メニュー，ピンの折りたたみ | `space-name-hover`, `space-name-collapsed`, `space-name-menu`, `space-name-renamed` | 修正済み，VM 再確認待ち | シェブロンは名前の文字に中央揃えとし，メニューは New Folder と Delete Space… の前に区切り線を表示する（決定 72）． |
| `A-TabRows` | ピンと Today の行，スピナー，未読，クラッシュ，音声 | `sidebar-rows-selected`, `sidebar-rows-hover`, `sidebar-rows-pressed`, `sidebar-rows-rows`, `sidebar-rows-loading`, `sidebar-rows-unread`, `sidebar-rows-crashed`, `sidebar-rows-muted` | 一致 | `sidebar-rows-*` で読み込み済みピンの −，favicon の位置のスピナー，未読ドット，45% のクラッシュ行，音声とミュートのマークを確認した（決定 15，16，19，32）．通常ウィンドウの未ロード行は，プロファイルに保存済み favicon があれば表示する．キャッシュはオフスクリーンでテスト済みで，VM での確認を待つ．Private ウィンドウの未ロード行には地球のアイコンを表示する．カードは選択行の背景と影の行を参照． |
| `A-TabRows` | 分割セグメントの寸法，非フォーカス時の背景，favicon | `split-focus (a), split-commands (vertical, split)` | 修正済み，VM 再確認待ち | トークンテストとオフスクリーンテストは分割セグメントの寸法と両外観の非フォーカス時の背景を確認する．セグメントはロード済みタブが持つ favicon を表示する．通常ウィンドウの未ロードペインにはプロファイルの保存済み favicon を使う．画像が無ければ地球のアイコンを表示する．保存済み画像を使う経路は VM での確認を待つ． |
| `A-TabRows` | 複数選択 | — | 未実装 | 複数選択はフェーズ 5 より後に実装する（§7）． |
| `A-TabRows` | 選択行と選択セグメントの影 | `sidebar-rows-selected`, `split-focus-a` | 一致 | VM capture design-rowcontrast-1, `sidebar-rows-selected` と `split-focus-a` で，ライト外観の選択 Today 行とフォーカスセグメントに白いカードを確認した．ダーク外観の選択背景と影の細部は画像での再確認待ちで，オフスクリーン検査では確認済みである． |
| `A-TabRows` | 複数行の選択 | — | 相違（承認済み） | Phase 5 のサイドバーでは選択行は 1 行である．決定 17 にある複数選択は設計書 §7 で延期している． |
| `A-TabRows` | 読み込み中とクラッシュのアイコン | `sidebar-rows-loading`, `sidebar-rows-crashed` | 一致 | `sidebar-rows-loading` と `sidebar-rows-crashed` で favicon の位置のスピナーと，45% のクラッシュ行の警告アイコンを確認した（決定 15–16）． |
| `A-TabRows` | 未読の行とミュートした行 | `sidebar-rows-unread`, `sidebar-rows-muted` | 一致 | `sidebar-rows-unread` と `sidebar-rows-muted` で，右端のドットとタイトル横の斜線付きスピーカーを確認した（決定 16，19）． |
| `A-TabRows` | 行のアーカイブと閉じるボタン | `header-command-w`, `sidebar-rows-hover`, `sidebar-rows-pressed` | 一致 | `header-command-w` で現在の Today 行の ✕ の押下表示，`sidebar-rows-hover` で読み込み済みピンの − を確認した（決定 29，32）．行のツールチップの文言は撮影待ちである． |
| `A-TodayNewTab` | Today の区切り線，Clear，New Tab | `today (today, cleared, new-tab-row)` | 一致 | 区切り線と Clear が Today の上にあり，New Tab が先頭にある．構造検査は PASS．VM の実行 mp2． |
| `A-TodayNewTab` | Clear 後の区切り線 | `today (cleared)` | 一致 | Today が空になると区切り線が消える．構造検査は PASS．VM の実行 mp2． |
| `A-TodayNewTab` | Appearance で New Tab を非表示 | `today-new-tab-hidden` | 一致 | `today-new-tab-hidden` では New Tab を非表示にすると，区切り線と Clear の直下に Today の行が並ぶ（決定 93，116）． |
| `B-CreateSpace` | スペース作成フォーム | `space-name-create-page` | 修正済み，VM 再確認待ち | Profile カードに人物アイコンを表示し，フォームを開いている間はドックを隠す．`space-name-create-page` で再確認する． |
| `B-CreateSpaceStates` | スペース作成の成功と失敗 | `create-space-created`, `create-space-failure` | 一致 | VM capture design-rowcontrast-1, `create-space-failure` と `create-space-created` で，チャコール色の Create Space，標準文字色の Cancel，失敗時の文言，作成後のスペースを確認した（決定 70）．Creating… のスピナーは撮影待ちである． |
| `B-Drag` | サイドバーのドロップ位置，フォルダ上のホバー，拒否 | `organize-drop`, `organize-hover-open`, `dock-refused` | 修正済み，VM 再確認待ち | 9zz5（`ec83baf4`）のmacOS 27.2.1と26.4で，`organize-drop`のPNGにはドラッグ中の複製の手前を横切る挿入線が写り，閉じるアイコンはない．同名のJSONでは複製のArchive TabとMute Tabが非表示である．`organize-hover-open`のPNGとJSONでは複製がInnerに重なり，その下に子の行が見える．`screen-organize+png.out`の`folder_hover_opens`，`folder_hover_refolds`，`hover_drop`は，ホバーで一時的に開き，離れると閉じ，再度開いたInnerへのドロップが成功したことを示す．拒否の表示は次行を参照．複製が戻る動きとU20原本との照合は未確認． |
| `B-Drag` | 別プロファイルへのドロップ拒否 | `dock-refused` | 判定不能 | 決定68．9zz7（`ec83baf4`）では複製がProfile 1を覆っていた．9zz9（`d9f8fbe3`，`dockref-vm-27`と`dockref-vm-264`）では両OSの`dock-refused`のPNGで複製の下に末尾の点が見え，`dock-cells`の同じ点より薄い．`dock-refused`の同名JSONでは，窓の左下を原点に（x，y，幅，高さ）をptで表すと，Profile 1のセルは（124.5，8，5.5，32），複製は（48.75，31，157，41）である．`screen-dock+png.out`の`details.refused`では，サイドバー左上を原点にptで表した合成入力の位置（127.25，563）が`named`のセル（124.5，560，5.5，32）に入っている．撮影直前の値は`state=dot`，`inside=true`，`refused=true`，セルの`alpha=0.35`，`not_allowed=true`だった．`conditions`の`refused`，`escape`，`drop_refused`で拒否，Escapeでの解除，ドロップ後も元のスペースにタブが残ることを確認した．`drop_duration`が確認したのは復帰の設定時間0.1秒である．禁止カーソルのバッジの外観，復帰の軌跡と実時間は未確認． |
| `B-DragPage` | 分割を作るページ上のドロップ領域 | `split-commands-drop-target` | 一致 | `split-commands-drop-target` で決定 60 の半面の強調表示を確認した．比較対象は B-SplitStates の第 4 図である． |
| `B-Floating` | フローティングサイドバーの配置と内容 | `fullscreen-edge` | 相違 | `fullscreen-edge` のパネル配置は一致するが，モックの中立灰色に対して青緑に着色されている．B-Fullscreen の第 1 図は AppKit の全画面表示を指定しているが，ブラウザー全画面でも Chromium の Esc 長押しメッセージが出る． |
| `B-FloatingDark` | ダークのサイドバーの背景色 | `fullscreen-dark-floating`, `fullscreen-dark-docked` | 一致 | 実行9zza（`aeadf781`，macOS 27.2.1と26.4）で全画面を解除した通常ウィンドウをフローティング時と固定時に各1回撮影した．`screen-fullscreen+png.out`が示す4枚のPNGをsRGBに変換し，画像左上から(32, 250)を起点とする112×262画素の空白部分を測定した．各画像の29,344画素すべてが(22, 15, 31)で，[mock-values.json](research/mock-values.json)の`#160F1F`とのRGB差は(0, 0, 0)であった（`reports/floatingdark-2.md`，`reports/floatingdark-review-2.md`）．旧版`973f57e`で灰色に見えた原因は未確定である． |
| `B-FloatingMotion` | 端からの表示，待機時間，非表示 | `fullscreen-floating-before-reveal`, `fullscreen-dark-floating`, `fullscreen-floating-after-hide` | 一致 | `fullscreen-floating-before-reveal`，`fullscreen-dark-floating`，`fullscreen-floating-after-hide` で表示前・表示中・非表示後の静止状態を確認した．待機時間と動作時間は計測待ちである． |
| `B-Fullscreen` | ページとブラウザの全画面表示，端からの表示 | `fullscreen-page`, `fullscreen-browser`, `fullscreen-edge` | 相違 | `fullscreen-page` の Chromium の終了メッセージと `fullscreen-edge` の端からの表示は一致する．`fullscreen-browser` にも Chromium のメッセージが出るが，B-Fullscreen の第 1 図にはない． |
| `B-History` | 履歴削除のエラーバナーと Retry | `toasts-banner` | 判定不能 | 9zz3（`42a64429`）のmacOS 27.2.1と26.4では，`screen-toasts+png.out`の`images.banner`（800 × 600 px）に警告アイコン，`History not fully deleted`，本文`Some history files could not be removed. Ararat will try again.`，`Try Again`，閉じるボタン（×）が欠けずに写る．`conditions.failure_two_windows`と`conditions.profile_isolation`はともに`true`で，同じプロファイルの2ウィンドウにだけ表示された．U20原本との照合は未確認である． |
| `B-HistoryStates` | 履歴ストアの失敗と再試行 | `toasts-banner` | 修正済み，VM 再確認待ち | 両OSの9zz3（`42a64429`）で`images.banner`に写るのは失敗時だけである．`screen-toasts+png.out`の`conditions`では，閉じても削除要求が残り（`dismiss`，`dismiss_tracks`），再試行が失敗しても非表示のままで（`dismiss_retry_silent`），新たな失敗で再表示された（`new_failure`）．テストで再試行後に保留中の2件と両ウィンドウの警告が消えた（`retry_clears`）．再試行中，成功時，ダーク外観の画像は未確認である． |
| `B-Library` | Library のレールとアーカイブ一覧 | `keyboard-archive-list` | 判定不能 | 9zz8（`3016f2aa`，macOS 27.2.1と26.4）の`screen-keyboard-mainscope+png.out`で，両OSとも`ok=true`，`case_ok=true`，`exit=0`であった．`archive-list_screenshot`のPNGにはTodayの下に2件が並ぶ．ライト表示の4状態すべてで，レールのアイコンはラベルの上にあり，選択中のArchiveタイルは白い．ダーク表示とU20原本との一致は未確認である． |
| `B-LibraryStates` | アーカイブ一覧の状態 | `keyboard-archive-list`, `keyboard-archive-search`, `keyboard-archive-no-matches`, `keyboard-archive-empty` | 判定不能 | 両OSの9zz8で，`screen-keyboard-mainscope+png.out`の`archive-search_screenshot`には`?restore`の検索結果が1件，`archive-no-matches_screenshot`には`No matching tabs`，`archive-empty_screenshot`には`No archived tabs`が写る．一覧を含む8枚すべてで，＋は`Clear Archive…`に重ならない．各PNGと同名のJSONの`SidebarDockButton.frame`では，`New Space menu`の上端は下から41 pt（9 + 32），`Clear Archive…`の下端は53 ptで，間隔は12 ptである．ダーク表示とU20原本との一致は未確認である． |
| `B-Menus` | 行，スペース，分割のネイティブメニュー | `sidebar-rows-tab-menu`, `space-name-menu`, `split-commands-menu-open` | 修正済み，VM 再確認待ち | スペースのメニューに区切り線が 2 本ある（決定 72）．Today のメニューには Phase 5 の Add Split View があり，分割のメニューは決定 65 に従う． |
| `B-NoTab` | 空のページカードとショートカット案内 | `keyboard-no-tab` | 一致 | VM capture design-rowcontrast-1, `dock-cells` と `create-space-created` で，空のページカードに ⌘T New Tab と ⇧⌘L Open Library が出ることを確認した（決定 61）． |
| `B-SpacePaging` | ページ切り替え，スペースごとのお気に入り，ドックのクロスフェード | `dock-cells`，`dock-mid` | 判定不能 | 決定69．9zz7（`ec83baf4`，`dock-vm-27`と`dock-vm-264`）の`dock-cells`と`dock-mid`のPNGでは，DefaultからSpace 1に切り替わり，お気に入りはどちらもAに見える．両JSONで`frame.x`が8ptの`FavoriteTile.label`は`about:blank?dock-favorite-default`と`about:blank?dock-favorite-dock-0`である．ヘッダー（`SidebarHeaderView`），URL欄（`URLFieldBackgroundButton`），下部バー（`SpaceDockView`の親）の各`frame`は両撮影で一致する．`screen-dock+png.out`の`conditions`で`favorites_before`，`favorites_mid`，`favorites_after`が通り，同一プロファイルの各ページで異なるIDを確認した．`wheel_start`，`wheel_mid`，`wheel_settled`も通った．`mid_fractions`は撮影を呼び出す直前に保存した標本で，PNGに写った瞬間の値ではない．先頭2値は順に約0.933/0.067と0.874/0.126．両方の`dock-mid`のPNGでは移動先のSの背景が明るい．クロスフェードの推移と所要時間は未確認． |
| `B-Split` | 2 ペイン，フォーカスリング，共通のナビゲーション | `split-focus (a, b)` | 一致 | VM capture design-rowcontrast-1, `split-focus-a` と `split-focus-b` で，ペイン間の Look 色のフォーカスリングの移動，サイドバーの共通操作部，各ペインに対応するセグメントを確認した（決定 17，65）． |
| `B-SplitStates` | 複数ペイン，仕切り，ドラッグ，移動 | `split-commands-vertical`, `split-commands-split`, `split-focus-frozen`, `split-focus-release`, `dialogs-transfer` | 相違（承認済み） | `split-commands-split` には約 120 pt 幅のペインが 4 枚写っている．ペインは Arc と同様に縮小する（オーナーの決定，2026-11-20）．縦分割，10 pt の間隔，フォーカスリング，`split-divider-hover` のグリップは一致する． |
| `B-SplitStates` | 一つのサイドバー行に並ぶ 3 ペイン | `split-commands (vertical)` | 一致 | 縦の split でもセグメントは三つ横に並ぶ．構造検査は PASS．VM の実行 mp2． |
| `B-Tooltips` | ボタンと行のツールチップ，キーキャップ | `header-tooltip-toggle_sidebar`, `header-tooltip-back`, `header-tooltip-forward`, `header-tooltip-reload`, `header-command`, `header-command-r`, `header-command-w` | 一致 | `header-tooltip-back/-forward/-reload` と `header-command` で名称，キー，押下表示を確認した（決定 9）．`header-command-w` は行の ✕ の押下を示し，行のツールチップは撮影待ちである（決定 29）． |
| `B-WindowStates` | ウィンドウ枠，最小幅，非アクティブ状態 | `window-drag-sidebar` | 判定不能 | `window-drag-sidebar` では標準幅のアクティブ時の外枠が一致する．Yab に倣い，非アクティブ時もサイドバーは Look を保つ．mock の決定 71 のうち，非アクティブ時のサイドバーの扱いはこの仕様に置き換える．非アクティブ時の信号ボタン，狭幅・広幅のサイドバー，最小ウィンドウ幅は撮影待ちである． |
| `C-DialogHost` | ページカード上のダイアログ | `permission`, `permission-dialog`, `javascript`, `javascript-dialog`, `dialogs-permission`, `dialogs-permission-dialog`, `dialogs-long-origin`, `dialogs-long-origin-dialog`, `dialogs-javascript`, `dialogs-javascript-dialog`, `dialogs-queued-permission`, `dialogs-queued-permission-dialog`, `dialogs-split`, `dialogs-split-dialog` | 修正済み，VM 再確認待ち | ページ上のダイアログには，外観に応じて C-DialogHost と同じ暗転を使う．表示中のダイアログを隠してから次を表示する．`dialogs-javascript` と `dialogs-queued-permission` で再確認する． |
| `C-Downloads` | Library の進捗，ポップオーバー，全履歴 | `downloads-flight`, `downloads-ring`, `downloads-popover`, `downloads-library`, `downloads-popover-complete` | 修正済み，VM 再確認待ち | 9zx（`develop` `5d6e5583`）のmacOS 27.2.1と26.4では，処理中も完了後もポップオーバー本体は240 × 88 pxで，`Downloads`と`Open in Library`が表示される（`images.popover`，`images.popover-complete`）．`images.library`には処理中の1件が写る．U20原本との比較と動きの比較は行っていない． |
| `C-Downloads` | 進捗リングとファイルアイコンの移動 | `downloads-ring`, `downloads-flight` | 一致 | `downloads-ring` と `downloads-flight` で進捗リングと飛び始めのファイルアイコンを確認した（決定 81）．移動時間は[Arcの観測値](research/arc-dia-components.md#21-arc)に合わせて1.10秒とした．軌道は動画または計測での比較が必要である． |
| `C-Downloads` | 処理中と完了後のポップオーバー | `downloads-popover`, `downloads-popover-complete` | 相違 | 9zxの`images.popover`には`fixture.bin`，進捗バー（軌道全体が108 × 3 px），フォルダ・×・一時停止のボタンが写る．初回の画像ではmacOS 27.2.1の進捗は`3 KB of 1…min left`，26.4の進捗は`4 KB of 1…min left`と表示される．両OSの`images.popover-complete`には`comple…heck.txt`，`8 KB · 127.0.0.1`，フォルダ・四角内の矢印・ごみ箱のボタンが写る．モックの仕様では処理中は一時停止とキャンセルのみ，完了行のホバー時はFinder表示と削除である． |
| `C-Downloads` | Libraryのダウンロード履歴の行間隔 | `downloads-library`, `downloads-library-multirow`, `downloads-library-status-synthetic` | 一致 | macOS 27.2.1と26.4の9zx（`5d6e5583`）の`images.library`には，`Search Downloads`と`Clear All`が写る．左レールを含むサイドバーの幅は417 pxである．実行中の1行には，`fixture.bin`，ステータスの全文`6.0/1,024 KB, 6 mins left`，フォルダ・×・一時停止のボタンが写る．9zz1（`f09ed316`）の`screen-downloads+png.out`では，両OSとも`page_row_deltas_pt`は`[56]`である．完了した`resume-check.bin`と`complete-check.txt`の行の上端は56 pt離れている（27.2.1は`screen-downloads+png.ararat-prompts-downloads-library-multirow-D8EE995D-1ED2-4650-92F2-A4BD8706EA5A.png`，26.4は`screen-downloads+png.ararat-prompts-downloads-library-multirow-FDB19136-2E5B-4014-95E6-87F513D790B0.png`）．この間隔は[Ararat](architecture.ja.md)が採用した[ArcのLibraryの参考値](research/arc-sidebar-layout.ja.md)と一致する．ArcのDownloads単独の実測値はない．9zz3（`42a64429`）の両OSでは，`screen-downloads+png.out`の`synthetic_status.text`はテスト用の長文`1,023.9/1,024 MB, 23 hours left`である．`text_width_pt`（約163.39）が`field_width_pt`（156）を超え（`overflows=true`），`images.library-status-synthetic`（800 × 600 px）では`1,023.9/1,024…23 hours left`と中央を省略している．`images.library`の実際の進捗は全文が写る．実際の進捗が表示幅を超えた場合の中央省略，アニメーション，U20原本との照合は未確認である． |
| `C-Extensions` | URL 欄のピン留め拡張機能とオーバーフロー行 | `ext-actions-action`, `ext-actions-overflow`, `ext-actions-three-actions` | 修正済み，VM 再確認待ち | オーバーフロー行に，お気に入りの列とそろえた高さ 32 pt の背景付きタイルを描く． |
| `C-Extensions` | 拡張機能アクションのオーバーフロー | `ext-actions-overflow`, `ext-actions-three-actions` | 修正済み，VM 再確認待ち | タイルにはモックのライト・ダーク各表示の背景色を使う．複数アクションの配置は再確認する． |
| `C-Permissions` | 権限の確認とブロック済みサイトの表示 | `permission-dialog`, `site-controls-popover` | 相違 | `permission-dialog` の上端中央の配置と `permission` の赤いブロック表示は一致する（決定 80，83）．シートはオリジンと権限のテキスト，枠付きボタン 3 個を表示し，アイコン，説明，Remember のチェックボックスがない．ブロック時のツールチップは撮影待ちである． |
| `C-SiteControls` | 撮影タイルとセキュリティ表示 | `site-controls (popover, certificate)` | 相違（承認済み） | モックには撮影と翻訳の操作が4つある（決定77）．ポップオーバーには領域とページ全体の撮影タイルがある．設計書§7で延期したのは，このポップオーバーに縦長キャプチャと翻訳のタイルを追加することである． |
| `C-SiteControls` | 縦長キャプチャ，翻訳，拡張機能グリッド，Developer Mode，Block Ads & Trackers | — | 未実装 | ポップオーバーにはこれらの操作項目がない．翻訳できるページでは，URL欄，コマンドバー，ページのコンテキストメニューから翻訳できる．固定した拡張機能はURL欄かオーバーフロー行に並ぶ．オーナーはブロッカーを内蔵しないと決めた（§9）． |
| `C-SiteControlsStates` | ポップオーバーの各状態の寸法 | `site-controls-popover`, `site-controls-overlay`, `site-controls-toast` | 相違 | `site-controls-popover` の幅は決定 76 のとおり 262 pt である（2026-12-13，macOS 26.4 の VM の site-controls 検査で内容 262 × 184 pt，余白 16 pt）．背景は半透明で，Settings 行がない．このポップオーバーへの縦長キャプチャと翻訳の追加は延期している（決定 77）．フッター，`site-controls-overlay`，`site-controls-toast` は一致する（決定 5，78）． |
| `C-SiteControlsStates` | 証明書シート | `site-controls-certificate` | 一致 | `site-controls-certificate` で，セキュリティフッターからシステムの証明書シートが開くことを確認した（決定 5）． |
| `C-UrlField` | ホスト名，プレースホルダー，末尾のボタン | `urlfield (host, placeholder, internal, long-host)` | 一致 | VM capture design-rowcontrast-1, `urlfield-host`，`urlfield-placeholder`，`urlfield-internal`，`urlfield-long-host` で，短いホスト名の全体，プレースホルダー，内部アドレス，右端の操作を確認した（決定 73）．Look 色のカスタムフォーカス枠は画像での再確認待ちである． |
| `C-UrlField` | 長いホスト名と狭い URL 欄 | `urlfield (long-host, long-host-narrow)` | 一致 | VM capture design-rowcontrast-1, `urlfield-long-host` と `urlfield-long-host-narrow` で，`cac6112` の修正後は両方の幅で末尾が切れず，ホスト名の後半が残ることを確認した． |
| `CommandBar` | 概要のコマンドパネル | `commandbar-search`, `commandbar-recent` | 相違（承認済み） | VM capture design-rowcontrast-1, `commandbar-search` と `commandbar-recent` で，ウィンドウの暗転，ページカード中央のパネル，アクセント色の選択行，キーヒントを確認した．U23 は決定 84 に従い Return で開き，モックの Tab 補完のヒントを表示しない． |
| `D-CommandBar` | 検索を先頭に出す入力欄と履歴 | `commandbar-search` | 一致 | VM capture design-rowcontrast-1, `commandbar-search` で，先頭の検索行の選択に Look のアクセントが使われ，次に履歴が続き，インライン補完がないことを確認した（決定 84）． |
| `D-CommandBarPanels` | コマンドパネルの各状態 | `commandbar-search`, `commandbar-settings`, `commandbar-open-url`, `commandbar-recent`, `commandbar-edit-url` | 修正済み，VM 再確認待ち | Recent の右端に Today または Pinned を表示する．Edit URL は search-first の規則に従い Open URL の 1 行を表示する（決定 84）． |
| `D-CommandBarRows` | 結果行の寸法，内側余白，行間 | — | 一致 | 対応表に記載した行と入力欄の寸法は一致した．行の外観は未確認である． |
| `D-ErrorPages` | オフラインと DNS のエラー | `errorpages-offline`, `errorpages-dns` | 修正済み，VM 再確認待ち | オフラインの fixture は docs.example.org への遷移を Chromium の切断エラーで失敗させ，遷移先のホスト名を表示する（決定 87）． |
| `D-FindBar` | ページ内検索バーと件数 | `header-find-bar`，`keyboard-find-count`，`keyboard-find-no-match` | 修正済み，VM 再確認待ち | 入力欄の右端の表示枠に件数を左揃えで表示する．現在の検索の途中結果が届くとスピナーを表示し，0 件が確定すると赤い Not found を表示してシェブロンを無効にする． |
| `D-FindBarPage` | ページ上の検索バー | `header-find-bar`，`keyboard-find-count`，`keyboard-find-no-match` | 修正済み，VM 再確認待ち | ページの右上に，欄内の件数，シェブロン，0 件確定時の表示を備えた検索バーを出す． |
| `D-LittleWindow` | バー，Open in メニュー，プロファイルメニュー，コマンドバー | `little-window-bar`, `little-window-profile-menu`, `little-window-space-menu`, `little-window-command-bar` | 修正済み，VM 再確認待ち | アドレスはバーの先頭から 90 pt の位置と Copy Link の間の中央に置き，プロファイルチップから 16 pt 以上離す．2 つのメニューはダーク表示で行を左にそろえ，Edit URL パネルもダーク表示にする（決定 89）． |
| `D-PrivateWindow` | プライベートウィンドウと URL 欄のマスク | `private-window` | 相違 | `private-window` のダーク外観，マスク，Private 表示は一致する（決定 86）．サイドバーには Today，Clear，Library，+ があり，New Tab と表示され，終了時の削除を説明する脚注がない． |
| `D-PrivateWindowEmpty` | 空のプライベートウィンドウ | — | 相違 | 実装では最後のタブを閉じるとプライベートウィンドウも閉じる．モックは空のプライベートウィンドウを描く．オーナー判断待ち． |
| `D-SadTab` | クラッシュした Today タブとピン | `errorpages-today-crash`, `errorpages-pin-crash` | 修正済み，VM 再確認待ち | ページには悲しい顔のウィンドウを表示する．サイドバーの行には A-TabRows で指定された警告アイコンを使う（決定 16）． |
| `D-TabSwitcher` | Control-Tab の切り替え画面 | `commandbar-tab-switcher` | 修正済み，VM 再確認待ち | ウィンドウ中央の切り替え画面にページのサムネイルまたは大きな favicon と，現在のキー割り当てを表示する．`about:blank` と `about:srcdoc` がコミットされた場合は globe を表示する．オーナーは 156 × 104 pt のプレビューと 150 ms の表示待ちを承認した（Yab が報告した Arc の実測値）． |
| `D-Toasts` | コピー完了，Clear の Undo，失敗バナー | `toasts-toast`, `toasts-banner` | 相違 | Link copied は 14 pt のリンクアイコン付きで，ページ下部に高さ 40 pt で表示する．モックはサイドバー内に高さ 36 pt で表示する．リンクアイコンと履歴削除失敗の警告カードは VM 再確認待ち，Undo と更新準備完了は撮影待ちである． |
| `D-Toasts` | 更新準備完了とRestart | — | 未実装 | 更新の準備が整うと，Settings › About の Restart to Update か Sparkle の標準ダイアログから再起動できる．Restart ボタンを常時表示するトーストはない． |
| `Dark` | ダークのブラウザ全体 | `fullscreen-dark-docked` | 相違 | `973f57e` の `fullscreen-dark-docked` は中間の灰色の背景と明るい灰色の選択行を示した．現行コードは実測の黒に近い背景と 19.5% の白のオーバーレイを使い，design-rowcontrast-1 にダーク外観で dock 固定の全画面画像がないため，画像での再確認は保留である． |
| `E-About` | About と更新状態 | `settings-about-about` | 修正済み，VM 再確認待ち | About と Sparkle の各行を実装した．アプリアイコンは，ボードの図を macOS のアイコンの grid に合わせたもの（`macos/Resources/AppIcon.svg`，`macos/scripts/make-app-icon.sh` で生成）．以前のバンドルは Chromium のロゴを表示していた． |
| `E-AirTraffic` | ルーティング規則と移動先の編集 | `settings-air-traffic-settings-air-traffic`, `settings-air-traffic-settings-air-traffic-default-before-press` | VM再確認待ち | design-rowcontrast-1のキャプチャで空のルート一覧，既定の行き先，テスト欄，アクセント色のステッパーを確認した．新規workspaceにはGoogle Meetの規則が1行入る．この行と行き先の開いたメニューは比較画像待ちである． |
| `E-Appearance` | 外観の設定 | `settings-appearance-appearance`, `settings-appearance-theme-light`, `settings-appearance-theme-dark`, `settings-appearance-theme-system` | 相違 | VM capture design-rowcontrast-1, `settings-appearance-appearance` と `settings-appearance-theme-dark` で選択部とスイッチに Look のアクセント色を確認した．Theme，Look，New Tab row，Tooltips は一致し，Page zoom は未実装である（決定 92）． |
| `E-Controls` | 設定画面のコントロールと操作時の状態 | `settings-frame-frame`, `settings-appearance-appearance`, `settings-shortcuts-shortcuts-recorder` | 一致 | VM capture design-rowcontrast-1, `settings-frame-frame`，`settings-appearance-appearance`，`settings-shortcuts-shortcuts-recorder` でステッパー，スイッチ，選択セグメント，録音欄のフォーカスリングのアクセント色が一致した（決定 104）．主要ボタンの押下時は比較画像待ちである． |
| `E-Extensions` | インストール済み一覧，プロファイルメニュー，レビュー | `settings-extensions-extensions`, `settings-extensions-extensions-profile2`, `settings-extensions-extensions-review` | 相違 | `settings-extensions-extensions` と `settings-extensions-extensions-review` でプロファイル選択，インストール済みの行，Review… の状態を確認した（決定 102）．Add from Arc は下の未実装行に記録する． |
| `E-Extensions` | Add from Arc | — | 未実装 | ほかのAraratプロファイルにあるWeb Storeの拡張機能をインストールできる．Add from Arcは，Arcから取得できる拡張機能の一覧を確認するまで実装を見送っている（§14）．承認の規則は§9に定めている． |
| `E-Frame` | 設定画面のツールバー，レール，カード | `settings-frame-frame`, `settings-toolbar-toolbar-top`, `settings-toolbar-toolbar-scrolled` | 相違 | `settings-frame-frame`と`settings-toolbar-top/-scrolled`では，外枠，スクロール時のタイトル，カードが一致する．現在は設定ペインの一覧でAboutの直前にSyncを登録している．レールの表示とTabs，Passwords，Aboutの直前の14 ptの余白はVMで再確認が必要である． |
| `E-General` | 既定のブラウザー，起動時の動作，ダウンロード | `settings-general-general` | 相違 | `settings-general-general`の撮影画像にはWarn before quittingが写っている．SearchとLanguageのグループ，Downloads行のパス，既定のブラウザー行の右端の操作ボタンまたは状態表示は写っていない（決定91）． |
| `E-General` | 検索候補の表示 | — | 判定不能 | Generalにはスイッチと，入力した検索語を既定の検索エンジンに送信する旨の説明がある．記録済みの画像にはこの行が写っておらず，配置とスイッチの各状態はモックと未照合である． |
| `E-General` | 既定の検索エンジン | — | 判定不能 | 既定の検索エンジンはProfilesでプロファイルごとに選ぶ．Generalには選択欄がない．Profilesの選択欄の外観は未照合である． |
| `E-General` | スペルチェック | — | 未実装 | Generalのスペルチェック設定はフェーズ7に延期している（§7）． |
| `E-LittleWindow` | ショートカット，移動先，閉じる動作，サイズと位置の保持 | `settings-little-window-little-window` | 一致 | `settings-little-window-little-window` で決定 99 の順序どおりに 5 行と各コントロールを確認した．ショートカットとスイッチの状態はフィクスチャの値である． |
| `E-Passwords` | プロファイルごとのスイッチ，保存済みパスワードと認証 | `settings-passwords-locked`，`settings-passwords-search` | 修正済み，VM 再確認待ち | 検索欄と追加ボタンは一覧カードの上に置き，一覧が空なら追加ボタンを残す．Chromium が生体認証の利用を記録すると Fill passwords を表示し，変更のたびに端末認証を求める．VM 用の検査は認証を模擬し，実機の Touch ID は未確認である． |
| `E-Passwords` | ログイン情報の詳細 | `settings-passwords-detail` | 修正済み，VM 再確認待ち | ユーザー名とパスワードは詳細ページで編集する．表示中のパスワードは選択して macOS の標準操作でコピーできる．編集後に Hide を選ぶと破棄を確認する．検査用画像ではパスワードを伏せ字にする．Web サイトは対象プロファイルで開き，Delete はログイン情報を削除する． |
| `E-Passwords` | Save Changes | — | 相違（承認済み） | ユーザー名かパスワードを編集すると Save Changes が表示される．パスワードの変更を破棄しても，ユーザー名の変更は保持する．モックでは Save Changes が省かれている． |
| `E-Passwords` | Import from Arc | — | 相違 | Arc からのパスワード取り込みは単位 (c) で追加する． |
| — | パスワードの保存・更新の確認 | `password-save`，`password-update`，`password-key-notNow`，`password-key-littleWindow` | ボードなし，設計判断 | 既存のページカードのダイアログと，表示アニメーション後の撮影は VM で確認済み．伏せ字のパスワード編集欄，自動保存・自動更新の完了確認，鍵ボタンは VM での再確認待ち． |
| `E-Privacy` | 閲覧データの消去，保持期間，Cookie とプライバシー設定 | `settings-privacy-privacy`, `settings-privacy-privacy-sheet` | 相違 | `settings-privacy-privacy` には仕様検討中の Protection 機能がない（決定 97）．`settings-privacy-sheet` は Cancel に塗りがあり，Clear Data を Clear と表示し，プロファイルを固定ラベルで示し，Site permissions のチェックボックスがない． |
| `E-Privacy` | ブロッカーと危険なサイトの警告 | — | 未実装 | PrivacyにはProtectionのスイッチがどちらもない．オーナーはコンテンツのブロックに拡張機能を使うと決めた（§9）．Safe Browsingで危険性の判定に使う情報源はオーナーの決定待ちである（§14）． |
| `E-Search` | 設定内検索と該当項目の強調 | `settings-search-search`, `settings-search-search-cleared` | 一致 | `settings-search-search` と `settings-search-search-cleared` で，レールに代わる検索結果，先頭結果の選択，対象行にスクロールした後の灰色の強調表示を確認した． |
| `E-Shortcuts` | ショートカット一覧，入力，競合の表示 | `settings-shortcuts-shortcuts`, `settings-shortcuts-shortcuts-recorder`, `settings-shortcuts-shortcuts-conflict`, `settings-shortcuts-shortcuts-refusal` | 一致 | `settings-shortcuts-*` でキーまたは None，入力欄，競合表示，システムによる拒否表示を確認した．検索欄と次・前のペインへ移動する行（決定 103）は画面外である． |
| `E-SpacePage` | スペース個別の設定 | `settings-spaces-space-page`, `dock-space-settings`, `settings-appearance-look-space-page` | 修正済み，VM 再確認待ち | `settings-spaces-space-page`，`dock-space-settings`，`settings-appearance-look-space-page` の見出し，ページ切替，各行は一致する．Delete Space の文字はボードの赤（`--red`: ライト #B3261E，ダーク #FF8A80）で，オフスクリーンのテストが描画後の画素と解決した色を読む． |
| `E-Spaces` | スペース一覧とスクロール方向 | `settings-spaces-spaces` | 修正済み，VM 再確認待ち | `settings-spaces-spaces` ではタブ数と ⌃N を固定幅の右側列に置いて一覧で縦に揃え，アイコンの文字をモックの 24 pt タイルに載せる．どちらもオフスクリーンのテストで確認する．ドラッグハンドル，シェブロン，Natural / Reversed は一致する（決定 95）． |
| `E-Sync` | 同期設定とデバイス | — | 判定不能 | Settings › SyncはRustコアに接続し，グループの作成，ペアリング，復旧，デバイス管理を行う．通常のワークスペースで同期を有効にするには，接続先の設定情報と初回のマージの承認が必要である．`--ararat-check=syncsettings`では，ループバック上の中継サーバーを介して，テスト用のピンを使う2つのプロファイルで動作を確認する．画面の外観はモックと未照合である． |
| `E-Tabs` | タブ設定とスペースへの移動 | `settings-tabs-settings-tabs`, `settings-spaces-space-page` | 修正済み，VM 再確認待ち | `settings-tabs-settings-tabs` に 2 行ともある．Archive Today’s tabs after のポップアップは内容に合わせた幅（モックでは 110 pt）で，行の右端に他の右寄せコントロールと同じく揃う．幅と位置はオフスクリーンのテストで確認する． |
| `E-Websites` | 既定とサイト別の権限 | `settings-websites-websites`, `settings-websites-site-row`, `settings-websites-site-page` | 相違 | `settings-websites-websites` の既定値の一覧は一致する．`settings-websites-site-page` は上書きした Camera のみを表示する（モックは全権限を並べる．決定 94）．Clear… は Delete Space と同じボードの赤になり，オフスクリーンのテストが描画後の画素を読む． |
| `Extensions` | ピン留めした拡張機能の概要 | `ext-actions-overflow`, `ext-actions-action` | 相違（承認済み） | サイドバーの既定幅 173 pt では，ピン留めしたアクションを URL 欄の下にタイルとして表示する（`ext-actions-overflow`，2026-12-05 にオーナーが承認）．幅が広い場合の `ext-actions-action` では，ピン留めしたアクションが URL 欄にあり，ヘッダーにはない（決定 42）．概要図のアクションメニューと権限プロンプトは撮影待ちである． |
| `F-Import` | インポート対象の選択，進捗，完了 | `onboarding (what-to-import, progress, done)` | 相違 | Workspace，History，Passwords をチェックボックスで選ぶ．完了画面にプロファイルごとの履歴とパスワードの結果を載せる（§7）． |
| `F-Import` | ログイン状態の引き継ぎとキーチェーン権限 | — | 相違 | パスワードの取り込み中に，必要に応じて macOS が Arc Safe Storage へのアクセス許可を求める．サインイン状態は対象外である． |
| `F-LookControls` | 透明度，Glass のデテント，粒状感，メニュー | `look-55-popover`, `look-detent-popover`, `look-glass-popover` | 一致 | VM capture design-rowcontrast-1, `look-55-popover`，`look-detent-popover`，`look-glass-popover` で，外観選択，波形，デテント，点灯した Glass ソケット，Grain ノブを確認した（決定 107，108，113）．Transparency 欄にはネイティブの青いフォーカス枠が残り，モックの描画には未展開のラベルがあり，… メニューは撮影待ちである． |
| `F-LookGallery` | プリセットとカラーピッカー | `look-55-popover` | 判定不能 | `look-55-popover` で極座標の色選択欄，チップのページ切替，色数を確認した（決定 109）．モックの描画がほぼ空で，照合には正常なモック画像が必要である． |
| `F-LookPopover` | Look ポップオーバーと色の入力欄 | `look-55-popover`, `look-glass-popover` | 修正済み，VM 再確認待ち | ポップオーバーの幅は 380 pt．色選択欄の上に外観の操作部を置き，最下段では Transparency と Grain を横に並べる（決定 109，113）． |
| `F-LookSidebar` | 設定値ごとのスペース色とサイドバー | `look-55-sidebar`, `look-detent-sidebar`, `look-glass-sidebar` | 一致 | `look-55-sidebar`，`look-detent-sidebar`，`look-glass-sidebar` で透明度に応じた着色と，スペース名を起点とするポップオーバーを確認した．着色の強さの厳密な一致は確認待ちである（決定 111）． |
| `F-LookStates` | カラーピッカー，プリセット，粒状感の各状態 | `look-55-popover`, `look-grain0-sidebar`, `look-grain5-sidebar`, `look-grain50-sidebar`, `look-grain100-sidebar` | 一致 | VM capture design-rowcontrast-1, `look-grain0-sidebar`，`look-grain5-sidebar`，`look-grain50-sidebar`，`look-grain100-sidebar` で，細かい粒状ノイズと紺の Look 上での Auto の明るい文字を確認した（決定 112，114）．ダーク外観で最も明るい不透明色とグラデーションの Look は VM で再確認待ちで，ユニットテストでは確認済みである． |
| `F-Onboarding` | ようこそ，ソース，対象選択，既定ブラウザ，進捗，完了，二つのエラー | `onboarding-welcome`, `onboarding-source`, `onboarding-what-to-import`, `onboarding-default-browser`, `onboarding-progress`, `onboarding-done`, `onboarding-error`, `onboarding-sibling-file` | 相違 | 取り込み対象と完了報告は §7 のとおり．パスワードの取り込み中に macOS が表示するキーチェーンの確認が，手順 3a に相当する． |
| `F-Onboarding` | ようこそとインポート元の検出 | `onboarding-welcome`, `onboarding-source` | 一致 | `onboarding-welcome` と `onboarding-source` で見出し，ボタン，ページドット，検索結果を確認した（決定 106）．Arc の行にはモックのラジオマークがない． |
| `F-Onboarding` | インポート対象と既定ブラウザの設定 | `onboarding-what-to-import`, `onboarding-default-browser` | 相違 | Workspace，History，Passwords を項目ごとに選ぶ．モックには space 単位の選択とサインイン状態の項目もある（決定 106）．既定ブラウザの画面は一致する． |
| `F-Onboarding` | キーチェーンのアクセス要求 | — | 相違 | 取り込み中に macOS が Arc Safe Storage へのアクセスを確認する．Ararat に画面 3a は置かない． |
| `F-Onboarding` | 進捗と完了報告 | `onboarding-progress`, `onboarding-done` | 相違 | 処理中の項目を表示する．完了報告にはプロファイルごとの履歴とパスワードの結果を載せる．行はカードの中で折り返し，報告全体をスクロールできる． |
| `F-Onboarding` | インポートエラーと関連ファイルの警告 | `onboarding-error`, `onboarding-sibling-file` | 一致 | `onboarding-error` と `onboarding-sibling-file` で，エラーと警告の文言，重大度を示す色，各ボタンの一致を確認した（決定 106）． |
| `Floating` | フローティングサイドバーの概要 | `fullscreen-edge` | 相違 | `fullscreen-edge` のパネル配置は一致するが，中立灰色の箇所が青緑に着色され，ブラウザー全画面で Chromium の Esc 長押しメッセージが出る．非全画面の概要は撮影待ちである． |
| `Main` | メインウィンドウの概要 | `header-240` | 一致 | VM capture design-rowcontrast-1, `header-240` で白い選択 Today カード，ヘッダー，Today の区切り線，dock を確認した．Main のモック画像ではお気に入りがページに並ぶため，選択カードは A-TabRows を参照し，Main の細部の照合には正常なモック画像が必要である． |
| `Themes` | Look の概要，色レイヤー，スライダー | `look-55-popover`, `look-55-sidebar`, `look-detent-popover`, `look-detent-sidebar`, `look-glass-popover`, `look-glass-sidebar` | 一致 | VM capture design-rowcontrast-1, `look-55-sidebar`，`look-glass-sidebar`，`look-grain0-sidebar` で，透明度に応じた着色と紺の Look 上での Auto の明るい文字を確認した（決定 113–114）．スライダーとデテントはモックのソースに一致し，未展開のテンプレートにより画像での照合はサイドバーに限られる． |
