# TASK-294　Chromium の新しいタブのページが表示される経路

0.0.14 では，Chromium が暗黙に指定した新しいタブのページだけを同じタブの `about:blank` に置き換える．拡張機能が新しいタブのページを置き換えていれば，そのページを開く．アドレス入力，Add Split View，保存済みの行，拡張機能の `tabs.create` と `tabs.update` で明示した URL は維持する．起動，復元，Space の切り替えでも，選択済みの単独行を開く．

## 報告と一致する条件

通常の窓でタブを開いた直後に起きるなら，URL を省略した拡張機能の `tabs.create` が有力な候補になる．ポップアップにフォーカスがあれば `IDC_NEW_TAB`，別の窓が開いたなら `windows.create` や Chromium の新規ウインドウも候補になる．通常の ⌘T はコマンドバーを開くだけで，初回起動と Dock からの再表示も通常は既定タブを作らない．Stable 0.0.11／0.0.12 で実際にどの呼び出しがあったかは未確定．

- `macos/Sources/AraratUI/URLFieldContent.swift:32–47,74` は，タブなし，URL 未確定，`about:blank`，`chrome://newtab/` のいずれでも URL 欄を空にする．
- 修正前は，タブが増えると H:5310 の `syncTabs` が H:5314 の通知に先行した．H:5740 で Chromium 由来のタブに行 ID がなくても，Split の外では表示できた．H:5942 の通知では非表示の窓や別の窓にある選択を除く．
- `core/ararat-core/src/live.rs:934–944,984–1003,1059,1076–1098` は，未登録のタブに Today 末尾の行を作り，条件を満たしたアクティブなタブを選ぶ．行が表示範囲外の可能性もある．A:1607 で行 ID が戻る．12 月 9 日の単独行はこの処理と整合するが，手入力や Split 解除後の行とも区別できず，報告と同一の事象かは分からない．

## Little Window から通常窓にタブが増える経路（TASK-332）

Little Window で ⌘T を押すと通常窓に `about:blank` が開くという報告について，コード上で経路を確認した．既定の ⌘T と変更後のキーは，`KeyBindingsModel` が File › New Tab に割り当てる．Chromium の `CommandForKeyEvent` はその項目から `IDC_NEW_TAB` を取得する．メニューを選んだ場合も `commandDispatch:` から同じ `HostNativeWidgetMac::ExecuteCommand` に届く．Swift の `coreMenuCommand` は経由しない．

修正前の `dispatchWorkspaceCommand` は popup の `IDC_NEW_TAB` に対して偽を返した．Chromium の `NewTab` はタブストリップのない窓から `ScopedTabbedBrowserDisplayer` で同じプロファイルのタブ付き窓を取得または作成し，空の URL で前面にタブを追加した．拡張機能による置き換えがなければ，TASK-294 の修正で既定の新しいタブのページが `about:blank` になる．プライベートの popup では，この経路もプライベートのプロファイルを使う．Stable 0.0.11／0.0.12 の報告がこの経路だったかは未確定である．

TASK-332 では popup の New Tab を Ararat が処理する．通常のサイトが開いた popup にも Little Window が付くため，その窓のコマンドバーを開く．Little Window がない popup では Open Location と同様に項目を無効にし，別の窓に転送しない．

## 経路別の判定

行番号は 0.0.13 候補に本修正を加えたソースと Chromium 159.0.8154.113 を指す．表中の Chromium の相対パスは `chrome/browser/` から始まる．H は `engine/ararat/ararat_window_host.mm`，B は同ディレクトリの `ararat_main.mm`，M は `macos/Sources/Ararat/main.swift`，A は `macos/Sources/AraratKit/EngineAdapter.swift` を指す．「到達」は修正前に新しいタブのページが指定される条件を示す．

| 経路 | 修正前の分岐と停止箇所 |
| --- | --- |
| 起動時とプロファイル初回の既定タブ | B:769–779 が `--no-startup-window` を追加し，`ui/startup/startup_browser_creator.cc:1254–1271` で終了．`ui/startup/startup_tab_provider.cc:216,277` と `ui/startup/startup_browser_creator_impl.cc:476,654,723,794` の既定値には通常到達しない． |
| 起動済みプロセス，`--app` | 初回は同じ終了が `ui/startup/startup_browser_creator.cc:1436` に先行する．再起動要求は B:148,716–720 と同 cc:1603,1627 で位置引数があればアプリが処理する．位置引数がなければ Chromium 側に進み得る．同 cc:410–440 は HTTP(S)，file など許可された URL だけをアプリ窓に渡し，失敗時は通常起動へ進み得る． |
| 通常窓，プライベート窓 | H:851,899,4967 の窓の生成自体はタブを作らない．`ui/browser_commands.cc:950–991` の `OpenEmptyWindow` は空なら追加する．`ui/browser_tabstrip.cc:34–52,69` が空の URL を通常は `chrome://newtab/` に変えるため到達する．ウェブアプリには独自の既定値がある． |
| Chromium のセッション復元 | H:465–479 が起動設定を固定し，`engine/patches/ararat/browser-window-factory.patch:26–29` が窓を復元対象から外す．`ui/browser.cc:289–292,338`，`sessions/session_service.cc:122,419,610` で通常の復元を抑制する．窓を作る前の `ui/browser_commands.cc:957–963` で復元条件を満たす場合，`sessions/session_restore.cc:598` に既定値がある． |
| Ararat の復元，Dock | `core/ararat-ffi/src/lib.rs:1152–1168`，A:690–707，H:5010 は選択行とその履歴を復元する．`app_controller_mac.mm:1947` → B:699 → M:2419–2441 は既存窓を前面に出すか以前の選択を開く．保存済みの選択行も再表示する． |
| プロファイル切り替え，スペース移動，窓の再選択 | H:4388,6480–6512 のプロファイルと窓の作成は既定タブを追加しない．A:1371–1389,1452,2202，M:2700–2704 は以前の選択があれば再表示する． |
| 最後のタブを閉じる | `ui/browser.cc:630–642`，`engine/ararat/ararat_browser_window.cc:310,639`，H:5317 は窓の終了処理に進む．A:1290 は後続の行を開く．`ui/tabs/tab_strip_model.cc:1394`，`ui/browser_tab_strip_model_delegate.cc:532`，`ui/tabs/saved_tab_groups/saved_tab_group_on_close_helper.cc:79` にはグループ操作で代わりのタブを作る経路がある． |
| 拡張機能の無効化など | `extensions/extension_browser_window_helper.cc:138–144` は最後の拡張機能タブに既定ページを直接読み込むため到達する． |
| `tabs.create` | `extensions/api/tabs/tabs_api.cc:894,1156` が URL 省略時に既定ページを指定する．`extensions/open_tab_helper.cc:188,199,254` で既定は前面となり到達する． |
| `windows.create` | `extensions/api/tabs/windows_api.cc:885–890` で URL も移動タブもない通常窓なら到達する．空のポップアップには追加しない． |
| `chrome.search.query` | `extensions/api/search/search_api.cc:156–189` で検索 URL を指定するかエラーで終了する．新規タブと新規窓でも空の URL は渡さない． |
| `about:newtab` | `extensions/extension_tab_util.cc:1140` と Chromium 直下の `components/url_formatter/url_fixer.cc:608–624` を通ると `chrome://newtab/` に正規化されて到達する．`core/ararat-core/src/command_bar.rs:395` からの手入力は文字列をそのまま渡す． |
| `IDC_NEW_TAB` | H:648–664,2567–2576 → M:2945 はコマンドバーで止まる．空のブラウザは `engine/patches/ararat/empty-browser-menu-commands.patch:40` で処理を終了する．ポップアップからの転送や Chromium 内の直接実行は `ui/browser_command_controller.cc:819` → `ui/browser_commands.cc:1399–1415` で通常窓に追加し得る． |
| その他の Chromium 操作 | `ui/browser_actions.cc:1432`，`ui/tabs/tab_strip_model.cc:3078`，`ui/browser_commands.cc:1828,1851,1985` の追加操作，`ui/cocoa/applescript/window_applescript.mm:107,273,287`，既定のホーム `profiles/profile_impl.cc:1747,1751` でも到達し得る．Ararat の画面から各操作が使えるかは未確認． |
| アプリの URL がない操作 | M:4094,4106，A:1118,2269，H:4911 は候補なし，URL なし，不正 URL で読み込まない．M:3029 は Little Window に `about:blank` を指定する．H:4318–4323 の空 URL は検査専用． |
| Add Split View，アドレス指定 | `core/ararat-core/src/edit.rs:8,141`，A:920,954，M:4105–4106 → H:4833,5016 は該当する行に明示した URL を読み込む．この経路は維持する． |

## 修正と再発時の確認

拡張機能の `tabs.create` は，URL を省略しても読み込み前に既定値を補う．`tabs_api.cc` では `original_url_` の有無で区別し，指定された場合だけ検証済みの URL を記録する．`tabs.update` は URL を読み込むときに同じ記録を行う．通常窓，Little Window，履歴を伴う `AddRestoredTab` と履歴なしの復元にも，読み込み中だけ `base::AutoReset` で指定 URL を保持する．

`content/browser/renderer_host/navigation_controller_impl.cc` の `RewriteUrlForNavigation` で，`RewriteURLIfNecessary` の前に判定すると，拡張機能のページも空白になる．書き換え後の読み込み先が `search::IsWebUINewTabPageOrigin` に該当し，かつ `original_url` が指定 URL と一致しない場合に，読み込み先と表示用 URL をともに `about:blank` にする．タブの ID，前面指定，位置は維持する．拡張機能が `chrome://newtab/` を検索してタブを再利用する場合や，その URL を検出して転送する場合には，空白のタブは一致しない．

窓を閉じる途中で行 ID の通知が破棄されたり，通知が届く前にタブが別の窓に移ったりすると，行があってもタブに ID がない．この状態で行 ID を表示条件にすると普通のページまで隠れるため，`presentedActiveContents` は Split のペイン判定でだけ ID を要求する．`pageMatchesSyncSelection` は同期による選択だけを照合する．core は同じタブが ID なしで再通知されたら，既存の ID を `adopted` で再送し，対応する窓を更新する．

再発時は時刻，直前の操作，フォーカスのある窓の種類，拡張機能の API 呼び出しの有無を，既存の統合ログ `net.iodine2.ararat` の `lifecycle` に照合する．H:5193,5203,5777 が遷移の確定時と表示時に `new_tab_page` を記録する．`chrome` は Chromium が生成したタブの識別子か，`row` は行 ID の有無，`active` は表示対象のアクティブタブか，`split`，`popup`，`private` は窓の状態を示す．いずれも真偽値で，URL，履歴，識別子は記録しない．この記録だけでは API の呼び出し元やサイドバーのスクロール位置は特定できない．

## 検証

`engine/ararat/tests/check_new_tab_probe.py` で URL 書き換えと表示判定を抽出した．拡張機能による置き換えは修正前に失敗し，修正後は 9 件とも通過した．登録前や行 ID の受信前にタブを隠す検査は削除した．`standaloneNewTabReopensWhenSelectedAtRelaunch` は単独行が起動時に開き，復元が完了することを検査する．拡張機能の `#prepare-hidden` は URL 省略時の空白と明示時の新しいタブのページを確認する．Stable の実機操作は再現していない．

閉じる操作の取り消しと窓の移動で行 ID が届かない状態を core への再通知で再現した．修正前は 2 件とも `adopted` が空で失敗した．修正後は 2 件を含めて `ararat-core` の 1,364 件が通過し，65 件は ignored だった．Chromium 159 のコピーへのパッチ適用，変更した 3 翻訳単位と JavaScript の構文検査は通過した．Swift は `build-core.sh` の終了処理が今回禁止された `rm -rf` を使うため実行していない．エンジンのビルド，Swift の復元・選択試験，拡張機能と窓の操作を含む VM 試験は未確認．
