# TASK-269　BrowserView がない窓での通知と新しいタブ

Chromium 158.0.8127.107 と Ararat の窓の実装を照合した．`AraratWindowHostCore` は独自の Widget を作成し，`BrowserView::GetBrowserViewForNativeWindow` が検索する `kBrowserViewKey` を設定しない．`BrowserWindowFeatures` はこの窓に Chrome のツールバー，サイドパネル，フッターを作成しない．表の「到達」は操作から問題の参照までをソースで追った結果である．CHECK はリリース版でも停止する．null のメンバー参照は C++ の未定義動作であり，実機の終了シグナルまでは断定できない．

| 入口と参照先 | 到達条件 | 修正前の結果と対応 |
| --- | --- | --- |
| サイトの保存失敗，storage_pressure_bubble_view.cc 47 | 通常プロファイルで QuotaManagerImpl::NotifyWriteFailed が空き容量 2% 未満を検出し，通知間隔を過ぎて窓があれば到達する．OTR の GetStorageNotificationService は null．空き容量だけでは通知を保証しない． | null 参照．ToolbarButtonProvider::From が空なら，最後にアクティブだった窓の表示中のホストでトーストを表示する．表示できた場合だけ既定 1 日の通知間隔を開始する． |
| Cast 中の動画，media_remoting_dialog_view.cc 49 | タブのミラーリング中，対応する受信機と接続し，許可が未設定で RemotingBridge::Start から到達する．enable_remoting と enable_media_remoting は別の設定である．mDNS と DIAL の定期探索を無効にしても，MediaRouterDesktop の再操作から DiscoverSinksNow，DialRegistry::DiscoverNow，TryConnectDialDiscoveredSink が残る． | null 参照．表示先がなければ既存のダイアログを閉じる前にコールバックを false で完了する．CastRemotingConnector は今回の要求を拒否し，待機を解除する．プロファイルの許可設定は書き換えない． |
| 外部拡張の警告，extension_dialog_utils_views.cc 107 | 到達しない．ExternalInstallErrorDesktop の自動表示は GlobalErrorBubbleViewBase が BrowserView を確認する．メニューからの確認は WebContents の ExtensionInstallPromptShowParams を使う． | BrowserWindowInterface と DialogModel の 2 引数版を直接呼ぶと null 参照になるが，当該経路には呼び出しがない． |
| 拡張機能で固定後に閉じる，browser_commands.cc 1526 | tabs.update は通常窓とポップアップで PinTab に到達する．通常窓の IDC_CLOSE_TAB は dispatchWorkspaceCommand が close_tab に変換する．TYPE_POPUP と TYPE_APP_POPUP は ToastService の作成対象外で，CloseTab が早期に閉じる．tabs.remove は WebContents::Close を呼ぶ． | これらの操作から CHECK(browser_view) には到達しない．Chrome のアクションを直接実行した場合には停止し得る． |
| メモリセーバー，memory_saver_bubble_controller.cc 51 | タブの復帰はチップの表示モデルを更新する．InvokeAction には Chrome のページアクションの操作が必要で，Ararat にそのボタンはない． | 到達しない．直接呼ぶと CHECK_NE が失敗する． |
| リーディングリスト，browser_commands.cc 2193 | Chrome のメニュー，タブストリップ，サイドパネルがない．拡張機能の readingList は直接モデルに追加する．read-later.top-chrome 自体は HTTP(S) 限定の IsUrlSupported を通らない． | 追加成功後に SidePanelUI を参照する箇所には到達しない．直接呼んで追加に成功すると null 参照になる． |
| 切り取り，コピー，貼り付け，browser_actions.cc 2383，2400，2417 | Mac の main_menu_builder は cut:，copy:，paste: を送る．ページの右クリックは IDC_CONTENT_CONTEXT 系から WebContents を操作する．AcceleratorsCocoa はキー表示用の逆引きに使う． | IDC_CUT，IDC_COPY，IDC_PASTE を直接送ると CHECK_DEREF が失敗する．上記の操作からは到達しない． |
| JavaScript 最適化，Cookie，共有タブグループ，browser_actions.cc 922，1600，2137 | 各コントローラがページアクションを表示可能にしても，Chrome のアイコンをクリックする経路がない． | 到達しない．直接実行すると CHECK_DEREF が失敗する． |
| 固定と解除，browser_actions.cc 2268，2291 | PinnedActionToolbarButtonMenuModel のコマンドである．Ararat の拡張機能の固定と tabs.update はこのメニューを使わない． | 到達しない．直接実行すると CHECK_DEREF が失敗する． |
| 拡張機能のポップアップ，extension_popup.cc 303 | 表示時に到達する．ホストの Widget に常設した extension_anchor_ を GetReferenceButtonForPopup が返す．API は空のアンカーを拒否し，PopOutAction は同期実行する． | CHECK の対象は独自のアンカーの Widget である．BrowserView の欠如では失敗しない．終了と競合する場合は実機未確認． |
| ダウンロード，download_toolbar_ui_controller.cc 547，704 | BrowserWindowFeatures は BrowserView があるときだけ DownloadToolbarUIController を作る．downloads.setUiOptions は GetDownloadBubbleUIController が空なら呼び出さない． | バブルのアンカーに対する CHECK に到達しない． |
| 権限，chip_controller.cc 719 | AraratPermissionPrompt を使い，Ararat のロケーションバーは非表示で GetChipController も null． | 標準の quiet chip を押す経路がない．この CHECK は M162 までは非致命扱いでもある． |
| ズーム，zoom_bubble_manager_views.cc 27 | BrowserWindowFeatures は BrowserView があるときだけ ZoomBubbleManagerViews を作る． | ページのズームから CHECK に到達しない． |
| 決済，payment_handler_web_flow_view_controller.cc 1238 | 決済画面内のページ情報から呼ぶ．GetPageInfoIconView は同画面のチップか location_icon_view を返す． | CHECK の対象は決済画面内のビューであり，BrowserView の欠如では失敗しない． |
| Cast の選択画面，QR コード，スポイト | Cast は WebContents の矩形で中央に表示できる．QR は ToolbarButtonProvider の有無を確認する．Mac のスポイトは NSColorSampler を使う． | いずれも BrowserView の欠如では失敗しない．QR の bubble_shown_ は表示前に変更されるが，今回のクラッシュ修正の対象外とした． |
| 新しいタブ，new_tab_page_handler.cc 885，1215 と new_tab_page_feature_promo_helper.cc 201 | 通常プロファイルで chrome://new-tab-page/ を開くと到達する．既定の検索エンジンが Google なら分割時の chrome://newtab/ からも開く．TabFeatures::Init が WebUI に窓を関連付ける． | 既定で有効な NtpFooter の監視開始と表示更新で CHECK が失敗する．さらに遅延描画後に案内が SidePanelUI を参照する．各 UI がない場合は処理を終了する． |
| カスタマイズ，customize_chrome_page_handler.cc 563 | chrome://customize-chrome-side-panel.top-chrome/ の直接入力でも WebUI が生成される． | 同じフッターの CHECK が失敗するため，監視を開始しない． |

容量不足の通知にはサイト名を含めない．Chromium が選ぶ最後の窓は，保存に失敗したプロファイルとは限らない．通常窓と Little Window のトーストを使い，非表示，最小化，終了中，トーストを持たないポップアップでは表示しない．保存の失敗そのものと再試行はサイト側の扱いに従う．

## 検証と Chromium 更新時の検査

対象関数を抽出し，ツールバー，フッター，サイドパネルを持たない窓を模擬した．修正前に容量不足，Cast，フッター 3 か所，案内の計 6 件でアサーションが失敗し，修正後は表示先の有無を切り替えて全件が通った．実際の Chromium のクラッシュを VM で再現した結果ではない．

- `--ararat-check=toasts --disable-features=SystemNotifications` の storage_pressure は独立したサービスで表示不能，表示，再通知を順に試し，通知時刻とメッセージ，表示回数を確認する．media_remoting は実タブの確認を呼び，拒否の応答と非表示を確認する．ディスクを満杯にせず，Cast 機器も使わない．
- `--ararat-check=urlfield` の new_tab_page は遅延描画の完了を待つ．customize_chrome はカスタマイズ画面を開き，続く検査で設定画面へ遷移する．いずれもエンジンの再ビルド後に VM で実行する．
- `engine/scripts/browserview-gaps.py SRC` は chrome/browser の直接参照，CHECK_DEREF，代入直後の CHECK，CHECK_NE と参照を一覧にする．`engine/scripts/browserview-gaps.py OLD_SRC NEW_SRC` は同じ適用状態の新旧ツリーでファイルと式ごとの出現回数を比較し，増加分を表示して終了コード 1 を返す．行番号だけの変更は無視する．到達性は手動で判断する．別名を経由する参照，離れた文，条件コンパイルは解析しない．

パッチ対象 8 ファイルを Chromium の HEAD と照合し，コピーに適用して検査した．検査の候補はこの 8 ファイルで 6 件から 0 件になった．変更のないツリー同士の比較，差分検査の単体試験，画面遷移の検査用コマンドの許可条件，series とエクスポート，Ararat の 95 ファイルのハッシュを確認した．

`build-core.sh` は成功した．Swift の `swift build --build-tests --package-path macos --jobs 4` は `sandbox-exec: sandbox_apply: Operation not permitted` でマニフェストの処理中に停止した．親でこのビルドと上記の VM 検査を実行する必要がある．`check_dialog_containment_test.py` 31 行目は，終了判定に restored と littleWindowCleanupSucceeded がない時点の文字列を期待している．変更前の c48720fb でも同じ行で失敗した．
