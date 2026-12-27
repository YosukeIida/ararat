# TASK-294　Chromium の新しいタブのページが表示される経路

0.0.14 では，Add Split View と利用者がアドレスや保存済みの行を指定したときに，Chromium の新しいタブのページを開く．Chromium が既定値としてこのページを指定したときは，同じタブに `about:blank` を読み込む．保存済みの単独行は削除せず，利用者が選ぶまで自動で開かない．Split の復元ではペインを維持する．

## 報告と一致する条件

通常の窓でタブを開いた直後に起きるなら，URL を省略した拡張機能の `tabs.create` が有力な候補になる．ポップアップにフォーカスがあれば `IDC_NEW_TAB`，別の窓が開いたなら `windows.create` や Chromium の新規ウインドウも候補になる．通常の ⌘T はコマンドバーを開くだけで，初回起動と Dock からの再表示も通常は既定タブを作らない．Stable 0.0.11／0.0.12 で実際にどの呼び出しがあったかは未確定．

- `macos/Sources/AraratUI/URLFieldContent.swift:32–47,74` は，タブなし，URL 未確定，`about:blank`，`chrome://newtab/` のいずれでも URL 欄を空にする．
- 修正前は，タブが増えると H:5310 の `syncTabs` が H:5314 の通知に先行した．H:5740 で Chromium 由来のタブに行 ID がなくても，Split の外では表示できた．H:5942 の通知では非表示の窓や別の窓にある選択を除く．
- `core/ararat-core/src/live.rs:934–944,984–1003,1059,1076–1098` は，未登録のタブに Today 末尾の行を作り，条件を満たしたアクティブなタブを選ぶ．行が表示範囲外の可能性もある．A:1617 で行 ID が戻る．12 月 9 日の単独行はこの処理と整合するが，手入力や Split 解除後の行とも区別できず，報告と同一の事象かは分からない．

## 経路別の判定

行番号は 0.0.13 候補に本修正を加えたソースと Chromium 159.0.8154.113 を指す．表中の Chromium の相対パスは `chrome/browser/` から始まる．H は `engine/ararat/ararat_window_host.mm`，B は同ディレクトリの `ararat_main.mm`，M は `macos/Sources/Ararat/main.swift`，A は `macos/Sources/AraratKit/EngineAdapter.swift` を指す．「到達」は修正前に新しいタブのページが指定される条件を示す．

| 経路 | 修正前の分岐と停止箇所 |
| --- | --- |
| 起動時とプロファイル初回の既定タブ | B:769–779 が `--no-startup-window` を追加し，`ui/startup/startup_browser_creator.cc:1254–1271` で終了．`ui/startup/startup_tab_provider.cc:216,277` と `ui/startup/startup_browser_creator_impl.cc:476,654,723,794` の既定値には通常到達しない． |
| 起動済みプロセス，`--app` | 初回は同じ終了が `ui/startup/startup_browser_creator.cc:1436` に先行する．再起動要求は B:148,716–720 と同 cc:1603,1627 で位置引数があればアプリが処理する．位置引数がなければ Chromium 側に進み得る．同 cc:410–440 は HTTP(S)，file など許可された URL だけをアプリ窓に渡し，失敗時は通常起動へ進み得る． |
| 通常窓，プライベート窓 | H:851,899,4967 の窓の生成自体はタブを作らない．`ui/browser_commands.cc:950–991` の `OpenEmptyWindow` は空なら追加する．`ui/browser_tabstrip.cc:34–52,69` が空の URL を通常は `chrome://newtab/` に変えるため到達する．ウェブアプリには独自の既定値がある． |
| Chromium のセッション復元 | H:465–479 が起動設定を固定し，`engine/patches/ararat/browser-window-factory.patch:26–29` が窓を復元対象から外す．`ui/browser.cc:289–292,338`，`sessions/session_service.cc:122,419,610` で通常の復元を抑制する．窓を作る前の `ui/browser_commands.cc:957–963` で復元条件を満たす場合，`sessions/session_restore.cc:598` に既定値がある． |
| Ararat の復元，Dock | `core/ararat-ffi/src/lib.rs:1152–1168`，A:690–707，H:5012 は選択行とその履歴を復元する．`app_controller_mac.mm:1947` → B:699 → M:2419–2441 は既存窓を前面に出すか以前の選択を開く．既に保存された単独行なら再表示し得た． |
| プロファイル切り替え，スペース移動，窓の再選択 | H:4388,6480–6512 のプロファイルと窓の作成は既定タブを追加しない．A:1371–1389,1452,2202，M:2700–2704 は以前の選択があれば再表示し得た． |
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

空の URL だけを検査すると，拡張機能が既定値を補った後の呼び出しと既存タブの直接遷移を見落とす．B:690，H:1072 と Chromium 直下の `content/browser/renderer_host/navigation_controller_impl.cc:454–469,738,4729` で，明示した URL と一致しない新しいタブのページの読み込み先と表示用 URL をともに `about:blank` にする．判定には `search/search.cc:309` を使う．`tabs.create` の戻り値の ID，前面指定，位置などを保ち，拡張機能が後から同じタブを更新できるようにする．既定ページを置き換える拡張機能もこの経路では起動しない．

A:745 は未ロードの単独行を自動で開かない．H:5393,5647,5844 は通常窓とプライベート窓の行が未登録の間は表示せず，H:5162 で行と対応した時点で表示を更新する．M:2529 と A:2010 は選択が異なる場合にページを隠し，同じ Split のペインは許可する．

再発時は時刻，直前の操作，フォーカスのある窓の種類，拡張機能の API 呼び出しの有無を，既存の統合ログ `net.iodine2.ararat` の `lifecycle` に照合する．H:5198,5208,5784 が遷移の確定時と表示時に `new_tab_page` を記録する．`chrome` は Chromium が生成したタブの識別子か，`row` は行 ID の有無，`active` は表示対象のアクティブタブか，`split`，`popup`，`private` は窓の状態を示す．いずれも真偽値で，URL，履歴，識別子は記録しない．この記録だけでは API の呼び出し元やサイドバーのスクロール位置は特定できない．

## 検証

`engine/ararat/tests/check_new_tab_probe.py` で URL 書き換えと表示判定を抽出し，窓を出さずに検査した．修正前は 11 件中 5 件で失敗し，修正後は 11 件とも通過した．既定ページ，直接指定された内部ページ，別の行を開いている間の既定ページ，タブ登録前，行の対応前の 5 条件を再現した．Stable の実機操作は再現していない．

変更した 2 翻訳単位の構文検査，パッチ適用検査，拡張機能の JavaScript 構文検査，ナビゲーションとタブ切り替えの抽出検査，U16 の集計検査は通過した．Open 完了と PiP の既存の抽出検査は修正前からスタブが不足している．Swift のテストビルドは `sandbox-exec: sandbox_apply: Operation not permitted` で停止した．エンジンのビルド，Swift の復元・選択試験，拡張機能と窓の操作を含む VM 試験，全件は親セッションで確認する．
